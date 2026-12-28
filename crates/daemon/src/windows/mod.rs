//! 숨은 창 하나와 메시지 루프 하나로 동작하는 Windows 수집기.
//!
//! 상태는 스레드 로컬에 두고 `with`로만 빌린다. `with` 안에서는 메시지를 처리하게 만드는
//! 호출(메뉴, 메시지 상자, 트레이 아이콘)을 하면 안 된다. 창 프로시저가 다시 불려 이중으로 빌리게 된다.

mod autostart;
mod focus;
mod icon;
mod input;
mod keys;
mod tray;
mod viewer;

use keys::{KeyFilter, Wheel};
use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tracelog_core::{
    apps::Apps,
    recorder::{Recorder, Screen, Stamp, close_crashed_session},
};
use windows::{
    Win32::{
        Foundation::{
            ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM,
        },
        Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
        System::{
            LibraryLoader::GetModuleHandleW,
            Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification},
            RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification},
            SystemInformation::GetTickCount,
            Threading::{
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateMutexW, CreateWaitableTimerExW,
                INFINITE, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForSingleObject,
            },
            Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION},
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::{
                HRAWINPUT,
                KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            },
            WindowsAndMessaging::*,
        },
    },
    core::{GUID, HSTRING, PCWSTR, w},
};

const CLASS_NAME: PCWSTR = w!("TraceLogCollector");
const TIMER_TICK: usize = 1;
const TIMER_FRAME: usize = 2;
/// 기록기의 절전 판정 간격(60초)보다 충분히 짧아야 한다.
const TICK_MS: u32 = 20_000;
const TICK_TOLERANCE_MS: u32 = 5_000;
const FRAME_RETRY_MS: u32 = 500;
const INPUT_BATCH_MS: i64 = 4;

const GUID_CONSOLE_DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
const WTS_CONSOLE_DISCONNECT: usize = 2;
const WTS_REMOTE_DISCONNECT: usize = 4;
const WTS_SESSION_LOCK: usize = 7;
const WTS_SESSION_UNLOCK: usize = 8;

struct State {
    hwnd: HWND,
    dir: PathBuf,
    rec: Recorder,
    apps: Apps,
    clock: Clock,
    keys: KeyFilter,
    wheel: Wheel,
    hwheel: Wheel,
    /// 마지막 기록 이후 마우스가 움직인 양. 커서가 숨어 있을 때만 쓴다.
    moved: (i32, i32),
    locked: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// 상태를 빌려 `f`를 실행한다. 시작 전이나 종료 후에는 아무것도 하지 않는다.
fn with<R>(f: impl FnOnce(&mut State, Stamp) -> R) -> Option<R> {
    STATE.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        let now = s.clock.now();
        Some(f(s, now))
    })
}

impl State {
    fn save(&mut self) -> std::io::Result<()> {
        // 타임라인이 가리키는 앱 ID가 항상 apps.json에 있도록 먼저 저장한다.
        self.apps.save()?;
        self.rec.flush()
    }

    /// 화면 꺼짐, 잠금, 절전처럼 이후에 저장할 기회가 없을 수 있는 시점.
    fn pause(&mut self, now: Stamp) {
        self.rec.pause(now);
        // 실패하면 기록이 버퍼에 남고, 다음 주기에 다시 저장하면서 트레이에 알린다.
        let _ = self.save();
    }
}

/// 단조 시계로 잰 시간을 벽시계 시각에 더한다. 벽시계는 주기적으로 다시 맞춘다.
struct Clock {
    base_ms: i64,
    base: Instant,
    utc_offset_min: i16,
}

impl Clock {
    fn read() -> Self {
        let unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let mut tz = TIME_ZONE_INFORMATION::default();
        let bias = match unsafe { GetTimeZoneInformation(&mut tz) } {
            2 => tz.Bias + tz.DaylightBias,
            1 => tz.Bias + tz.StandardBias,
            _ => tz.Bias,
        };
        Clock {
            base_ms: unix.as_millis() as i64,
            base: Instant::now(),
            utc_offset_min: -bias as i16,
        }
    }

    fn now(&self) -> Stamp {
        Stamp {
            unix_ms: self.base_ms + self.base.elapsed().as_millis() as i64,
            utc_offset_min: self.utc_offset_min,
        }
    }
}

pub fn run(dir: PathBuf) -> Result<(), String> {
    let fail = |what: &str, e: &dyn std::fmt::Display| format!("{what}\n\n{e}");
    unsafe {
        // 핸들은 프로세스가 끝날 때까지 열어 둔다.
        let _instance = CreateMutexW(None, false, w!("Local\\TraceLog.Collector"))
            .map_err(|e| fail("시작하지 못했습니다.", &e))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Err(
                "TraceLog가 이미 실행 중입니다. 작업 표시줄의 트레이 아이콘을 확인하세요.".into(),
            );
        }

        fs::create_dir_all(&dir).map_err(|e| fail("데이터 폴더를 만들지 못했습니다.", &e))?;
        close_crashed_session(&dir).map_err(|e| fail("지난 기록을 정리하지 못했습니다.", &e))?;
        let apps = Apps::load(&dir).map_err(|e| fail("apps.json을 읽지 못했습니다.", &e))?;

        let hwnd = create_window().map_err(|e| fail("창을 만들지 못했습니다.", &e))?;
        let clock = Clock::read();
        let rec = Recorder::new(dir.clone(), screen(), clock.now());
        STATE.set(Some(State {
            hwnd,
            dir,
            rec,
            apps,
            clock,
            keys: KeyFilter::default(),
            wheel: Wheel::default(),
            hwheel: Wheel::default(),
            moved: (0, 0),
            locked: false,
        }));

        input::register(hwnd).map_err(|e| fail("입력 수신을 등록하지 못했습니다.", &e))?;
        focus::subscribe().map_err(|e| fail("앱 전환 알림을 등록하지 못했습니다.", &e))?;
        focus::refresh(false);
        // 아래 둘은 실패해도 20초 주기의 절전 감지가 대신하므로 계속 진행한다.
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let _ = RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        if SetCoalescableTimer(Some(hwnd), TIMER_TICK, TICK_MS, None, TICK_TOLERANCE_MS) == 0 {
            return Err(fail(
                "타이머를 만들지 못했습니다.",
                &windows::core::Error::from_thread(),
            ));
        }
        tray::update(hwnd, false);

        message_loop();
    }
    Ok(())
}

/// 입력이 들어오면 잠깐 모았다가 한꺼번에 처리한다. 마우스 이벤트마다 깨어나면
/// 8000Hz 마우스에서 문맥 전환만으로 CPU 목표를 넘는다.
unsafe fn message_loop() {
    unsafe {
        // Sleep은 최대 15.6ms까지 늘어져 이동 샘플링 간격(16ms)을 놓치므로 고해상도 타이머를 쓴다.
        // 만들지 못하면 모으지 않고 바로 처리한다.
        let timer = CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        );
        let mut msg = MSG::default();
        loop {
            let mut had_input = input::drain();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return;
                }
                had_input |= msg.message == WM_INPUT;
                DispatchMessageW(&msg);
            }
            match &timer {
                Ok(timer) if had_input => {
                    let due = -INPUT_BATCH_MS * 10_000; // 음수는 지금부터의 상대 시간 (100ns 단위)
                    if SetWaitableTimer(*timer, &due, 0, None, None, false).is_ok() {
                        WaitForSingleObject(*timer, INFINITE);
                    }
                }
                _ => {
                    let _ = WaitMessage();
                }
            }
        }
    }
}

pub fn show_error(message: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("TraceLog"),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// 메시지 전용 창은 탐색기 재시작이나 전원 알림 같은 브로드캐스트를 받지 못하므로,
/// 보이지 않는 일반 최상위 창을 쓴다.
unsafe fn create_window() -> windows::core::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("TraceLog"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

/// 모든 모니터를 합친 화면의 실제 픽셀 크기와 주 모니터의 배율.
fn screen() -> Screen {
    unsafe {
        let size = |i| GetSystemMetrics(i).clamp(1, u16::MAX.into()) as u16;
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        Screen {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            w: size(SM_CXVIRTUALSCREEN),
            h: size(SM_CYVIRTUALSCREEN),
            scale_pct: (dpi * 100 / 96) as u16,
        }
    }
}

fn last_input_ms(now: Stamp) -> Option<i64> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        // 두 값 모두 49.7일마다 0으로 돌아가므로 차이만 쓴다.
        GetLastInputInfo(&mut info)
            .as_bool()
            .then(|| now.unix_ms - i64::from(GetTickCount().wrapping_sub(info.dwTime)))
    }
}

fn tick(hwnd: HWND) {
    let screen = screen();
    with(|s, _| {
        s.clock = Clock::read();
        let now = s.clock.now();
        let input = if s.locked { None } else { last_input_ms(now) };
        s.rec.tick(now, input);
        s.rec.set_screen(now, screen);
    });
    // 전환 알림을 놓쳤을 때를 위한 확인
    focus::refresh(false);
    let saved = with(|s, now| {
        if s.rec.flush_due(now) {
            Some(s.save())
        } else {
            None
        }
    });
    match saved.flatten() {
        Some(result) => tray::update(hwnd, result.is_err()),
        None => tray::ensure(hwnd),
    }
}

/// 남은 기록을 저장하고 수집을 끝낸다.
fn stop() -> std::io::Result<()> {
    let result = with(|s, now| {
        s.rec.pause(now);
        s.save()
    });
    STATE.set(None);
    result.unwrap_or(Ok(()))
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_INPUT => input::on_raw_input(HRAWINPUT(lparam.0 as _)),
        WM_TIMER if wparam.0 == TIMER_TICK => tick(hwnd),
        WM_TIMER if wparam.0 == TIMER_FRAME => {
            let _ = unsafe { KillTimer(Some(hwnd), TIMER_FRAME) };
            focus::refresh(true);
        }
        WM_DISPLAYCHANGE => {
            let screen = screen();
            with(|s, now| s.rec.set_screen(now, screen));
        }
        WM_TIMECHANGE => {
            with(|s, _| s.clock = Clock::read());
        }
        WM_POWERBROADCAST => {
            on_power(wparam.0 as u32, lparam);
            return LRESULT(1);
        }
        WM_WTSSESSION_CHANGE => match wparam.0 {
            WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => {
                with(|s, now| {
                    s.locked = true;
                    s.pause(now);
                });
            }
            WTS_SESSION_UNLOCK => {
                with(|s, now| {
                    s.locked = false;
                    s.rec.resume(now);
                });
                focus::refresh(false);
            }
            _ => {}
        },
        WM_ENDSESSION if wparam.0 != 0 => {
            // 곧 강제 종료되므로 실패를 알릴 방법이 없다.
            let _ = stop();
        }
        WM_DESTROY => {
            tray::remove(hwnd);
            if let Err(e) = stop() {
                show_error(&format!("마지막 기록을 저장하지 못했습니다.\n\n{e}"));
            }
            unsafe { PostQuitMessage(0) };
        }
        tray::WM_TRAY => tray::on_message(hwnd, wparam, lparam),
        m if m == tray::taskbar_created() => tray::add(hwnd),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    // WM_INPUT은 기본 처리를 거쳐야 커널이 버퍼를 정리한다.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn on_power(event: u32, lparam: LPARAM) {
    match event {
        PBT_APMSUSPEND => {
            with(|s, now| s.pause(now));
        }
        PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
            // 사용자가 돌아왔는지는 입력으로 판단한다.
            with(|s, _| s.clock = Clock::read());
        }
        PBT_POWERSETTINGCHANGE => {
            let Some(setting) = (unsafe { (lparam.0 as *const POWERBROADCAST_SETTING).as_ref() })
            else {
                return;
            };
            let display_off = setting.Data[0] == 0;
            if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && display_off {
                with(|s, now| s.pause(now));
            }
        }
        _ => {}
    }
}

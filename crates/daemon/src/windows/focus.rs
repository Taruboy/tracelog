//! 활성 앱 추적. 실행 파일 이름만 쓰고 창 제목은 읽지 않는다.

use super::{FRAME_RETRY_MS, TIMER_FRAME, icon, with};
use tracelog_core::format::APP_UNKNOWN;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook},
            WindowsAndMessaging::{
                EVENT_SYSTEM_FOREGROUND, EnumChildWindows, GetForegroundWindow,
                GetWindowThreadProcessId, SetTimer, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
            },
        },
    },
    core::{BOOL, PWSTR},
};

/// UWP 앱의 창을 대신 소유하는 프로세스.
const FRAME_HOST: &str = "ApplicationFrameHost.exe";
/// 기록하지 않는 앱: 잠금 화면, 그리고 안내 창을 띄운 또 다른 자신.
const IGNORED: [&str; 2] = ["LockApp.exe", "tracelog.exe"];

pub fn subscribe() -> windows::core::Result<()> {
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if hook.is_invalid() {
        Err(windows::core::Error::from_thread())
    } else {
        Ok(())
    }
}

extern "system" fn on_foreground(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    refresh(false);
}

/// 지금 활성 창의 앱을 기록한다. UWP 앱의 실제 창이 아직 없으면 잠시 뒤 한 번 더 확인하고,
/// 그때(`last_try`)도 없으면 껍데기 프로세스 이름으로 기록한다.
pub fn refresh(last_try: bool) {
    let hwnd = unsafe { GetForegroundWindow() };
    let pid = pid_of(hwnd);
    // 전환 도중이거나 자기 메뉴가 떠 있으면 직전 앱을 유지한다.
    if pid == 0 || pid == std::process::id() {
        return;
    }
    let mut path = process_path(pid);
    if path.as_deref().map(file_name) == Some(FRAME_HOST) {
        match hosted_pid(hwnd, pid) {
            Some(pid) => path = process_path(pid),
            None if !last_try => {
                with(|s, _| unsafe { SetTimer(Some(s.hwnd), TIMER_FRAME, FRAME_RETRY_MS, None) });
                return;
            }
            None => {}
        }
    }
    if path
        .as_deref()
        .is_some_and(|p| IGNORED.contains(&file_name(p)))
    {
        return;
    }
    with(|s, now| {
        let id = path.map_or(APP_UNKNOWN, |p| {
            s.apps.id_for(file_name(&p), || icon::color(&p))
        });
        s.rec.focus(now, id);
    });
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

/// 기록에는 이것만 남긴다.
fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// 실행 파일 경로. 사용자 이름이 들어 있을 수 있어 아이콘을 읽은 뒤 버리고 저장하지 않는다.
fn process_path(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result.ok()?;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    (!file_name(&path).is_empty()).then_some(path)
}

/// 껍데기 창 안에서 다른 프로세스가 소유한 자식 창을 찾는다.
fn hosted_pid(frame: HWND, frame_pid: u32) -> Option<u32> {
    struct Search {
        frame_pid: u32,
        found: Option<u32>,
    }
    extern "system" fn visit(child: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let pid = pid_of(child);
        if pid != 0 && pid != search.frame_pid {
            search.found = Some(pid);
        }
        search.found.is_none().into()
    }
    let mut search = Search {
        frame_pid,
        found: None,
    };
    unsafe {
        let _ = EnumChildWindows(Some(frame), Some(visit), LPARAM(&raw mut search as isize));
    }
    search.found
}

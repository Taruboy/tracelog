//! 트레이 아이콘과 메뉴. 이 모듈의 함수는 `with` 안에서 부르면 안 된다.

use super::{autostart, viewer, with};
use std::{cell::Cell, path::Path, process::Command, sync::OnceLock};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

pub const WM_TRAY: u32 = WM_APP + 1;
const NIN_SELECT: u32 = WM_USER;
const NIN_KEYSELECT: u32 = WM_USER + 1;

const CMD_VIEW: usize = 1;
const CMD_OPEN_DATA: usize = 2;
const CMD_AUTOSTART: usize = 3;
const CMD_QUIT: usize = 4;

const TITLE: &str = concat!("TraceLog ", env!("CARGO_PKG_VERSION"));

thread_local! {
    static ADDED: Cell<bool> = const { Cell::new(false) };
    static SAVE_FAILED: Cell<bool> = const { Cell::new(false) };
}

/// 탐색기가 다시 시작되어 아이콘을 새로 등록해야 할 때 오는 메시지.
pub fn taskbar_created() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let status = if SAVE_FAILED.get() {
        "저장 실패, 다시 시도하는 중"
    } else {
        "기록 중"
    };
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: WM_TRAY,
        ..Default::default()
    };
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    for (to, from) in data
        .szTip
        .iter_mut()
        .zip(format!("{TITLE} · {status}").encode_utf16())
    {
        *to = from;
    }
    data
}

pub fn add(hwnd: HWND) {
    unsafe {
        let mut data = icon_data(hwnd);
        let icon = GetModuleHandleW(None).and_then(|module| {
            LoadImageW(
                Some(module.into()),
                PCWSTR(1 as _), // build.rs의 아이콘 리소스 번호
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_SHARED,
            )
        });
        data.hIcon = icon.map(|i| HICON(i.0)).unwrap_or_default();
        // 로그인 직후에는 작업 표시줄이 아직 없어 실패할 수 있다. 다음 주기에 `ensure`가 다시 시도한다.
        let added = Shell_NotifyIconW(NIM_ADD, &data).as_bool();
        if added {
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
        ADDED.set(added);
    }
}

pub fn ensure(hwnd: HWND) {
    if !ADDED.get() {
        add(hwnd);
    }
}

pub fn update(hwnd: HWND, save_failed: bool) {
    let changed = SAVE_FAILED.replace(save_failed) != save_failed;
    if changed && ADDED.get() {
        let mut data = icon_data(hwnd);
        data.uFlags = NIF_TIP | NIF_SHOWTIP;
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
    ensure(hwnd);
}

pub fn remove(hwnd: HWND) {
    if ADDED.replace(false) {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd)) };
    }
}

pub fn on_message(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    if matches!(
        lparam.0 as u32 & 0xFFFF,
        WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT
    ) {
        let (x, y) = (wparam.0 as u16 as i16, (wparam.0 >> 16) as u16 as i16);
        match unsafe { show_menu(hwnd, x.into(), y.into()) } {
            Ok(CMD_VIEW) => {
                // 버퍼에 있는 최근 기록까지 보이도록 먼저 저장한다.
                if let Some((dir, saved)) = with(|s, _| (s.dir.clone(), s.save())) {
                    update(hwnd, saved.is_err());
                    if let Err(e) = viewer::open(&dir) {
                        super::show_error(&format!("뷰어를 열지 못했습니다.\n\n{e}"));
                    }
                }
            }
            Ok(CMD_AUTOSTART) => {
                if let Some(dir) = with(|s, _| s.dir.clone())
                    && let Err(e) = autostart::toggle(&dir)
                {
                    super::show_error(&format!("자동 실행 설정을 바꾸지 못했습니다.\n\n{e}"));
                }
            }
            Ok(CMD_OPEN_DATA) => {
                if let Some(dir) = with(|s, _| s.dir.clone()) {
                    open_folder(&dir);
                }
            }
            Ok(CMD_QUIT) => {
                let _ = unsafe { DestroyWindow(hwnd) };
            }
            _ => {}
        }
    }
}

/// 고른 명령의 번호. 아무것도 고르지 않으면 0.
unsafe fn show_menu(hwnd: HWND, x: i32, y: i32) -> windows::core::Result<usize> {
    unsafe {
        let autostart = with(|s, _| s.dir.clone()).is_some_and(|dir| autostart::enabled(&dir));
        let check = if autostart { MF_CHECKED } else { MF_UNCHECKED };
        let menu = CreatePopupMenu()?;
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &HSTRING::from(TITLE))?;
        AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
        AppendMenuW(menu, MF_STRING, CMD_VIEW, w!("오늘의 로그 보기"))?;
        AppendMenuW(menu, MF_STRING, CMD_OPEN_DATA, w!("데이터 폴더 열기"))?;
        AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
        AppendMenuW(
            menu,
            MF_STRING | check,
            CMD_AUTOSTART,
            w!("Windows 시작 시 자동 실행"),
        )?;
        AppendMenuW(menu, MF_STRING, CMD_QUIT, w!("종료"))?;
        // 앞으로 가져와야 메뉴 바깥을 눌렀을 때 닫힌다.
        let _ = SetForegroundWindow(hwnd);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let picked = TrackPopupMenu(menu, flags, x, y, None, hwnd, None);
        DestroyMenu(menu)?;
        Ok(picked.0 as usize)
    }
}

/// 셸 확장이 이 프로세스에 로드되지 않도록 탐색기를 따로 실행한다.
fn open_folder(dir: &Path) {
    let windir = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    if let Err(e) = Command::new(Path::new(&windir).join("explorer.exe"))
        .arg(dir)
        .spawn()
    {
        super::show_error(&format!("데이터 폴더를 열지 못했습니다.\n\n{e}"));
    }
}

//! 뷰어를 별도 프로세스로 띄운다. 이미 떠 있으면 그 창을 앞으로 가져온다.

use std::{
    cell::RefCell,
    io,
    path::Path,
    process::{Child, Command},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{
            EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowThreadProcessId, IsIconic,
            IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindowAsync, WS_EX_NOACTIVATE,
        },
    },
    core::BOOL,
};

const EXE: &str = "tracelog-viewer.exe";

thread_local! {
    static RUNNING: RefCell<Option<Child>> = const { RefCell::new(None) };
}

/// 뷰어는 앞으로 나올 때 스스로 기록을 다시 읽는다.
pub fn open(data_dir: &Path) -> io::Result<()> {
    RUNNING.with_borrow_mut(|running| {
        if let Some(child) = running
            && child.try_wait()?.is_none()
        {
            if let Some(window) = window_of(child.id()) {
                unsafe {
                    if IsIconic(window).as_bool() {
                        let _ = ShowWindowAsync(window, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(window);
                }
            }
            return Ok(());
        }
        let exe = std::env::current_exe()?.with_file_name(EXE);
        let child = Command::new(&exe)
            .arg("--data-dir")
            .arg(data_dir)
            .spawn()
            .map_err(|e| io::Error::new(e.kind(), format!("{}\n{e}", exe.display())))?;
        *running = Some(child);
        Ok(())
    })
}

fn window_of(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        found: Option<HWND>,
    }
    extern "system" fn visit(window: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        if pid == search.pid && unsafe { IsWindowVisible(window) }.as_bool() {
            // Tauri는 화면에 나타나지 않는 보조 창도 "보이는" 상태로 만들어 둔다.
            let style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
            if style & WS_EX_NOACTIVATE.0 == 0 {
                search.found = Some(window);
            }
        }
        search.found.is_none().into()
    }
    let mut search = Search { pid, found: None };
    // 찾아서 멈춘 것도 오류로 돌아오므로 결과는 `found`로만 판단한다.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
    search.found
}

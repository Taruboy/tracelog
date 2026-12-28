//! TraceLog 수집기. 트레이에 상주하며 활동 수치만 기록한다.
//!
//! 사용법: tracelog.exe [--data-dir <폴더>]

#![windows_subsystem = "windows"]

#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match tracelog_core::data_dir_from_args().and_then(windows::run) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            windows::show_error(&message);
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
compile_error!("TraceLog 수집기는 아직 Windows만 지원합니다.");

//! TraceLog 수집기. 트레이에 상주하며 활동 수치만 기록한다.
//!
//! 사용법: tracelog.exe [--data-dir <폴더>]

#![windows_subsystem = "windows"]

#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match data_dir().and_then(windows::run) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            windows::show_error(&message);
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn data_dir() -> Result<std::path::PathBuf, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let dir = match args.as_slice() {
        [] => {
            let base =
                std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA를 찾을 수 없습니다.")?;
            std::path::Path::new(&base).join("TraceLog").join("data")
        }
        [flag, dir] if flag == "--data-dir" => dir.into(),
        _ => return Err("사용법: tracelog.exe [--data-dir <폴더>]".into()),
    };
    std::path::absolute(&dir).map_err(|e| format!("데이터 폴더 경로가 올바르지 않습니다: {e}"))
}

#[cfg(not(windows))]
compile_error!("TraceLog 수집기는 아직 Windows만 지원합니다.");

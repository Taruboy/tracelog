//! OS에 의존하지 않는 TraceLog 공통 코드: 저장 형식, 기록기, 앱 목록, 하루 통계.

pub mod apps;
pub mod day;
pub mod format;
pub mod recorder;

use std::path::{Path, PathBuf};

/// 수집기와 뷰어가 같은 폴더를 쓰도록 명령줄에서 데이터 폴더를 정한다.
/// 인자가 없으면 `%LOCALAPPDATA%\TraceLog\data`.
pub fn data_dir_from_args() -> Result<PathBuf, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let dir = match args.as_slice() {
        [] => {
            let base =
                std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA를 찾을 수 없습니다.")?;
            Path::new(&base).join("TraceLog").join("data")
        }
        [flag, dir] if flag == "--data-dir" => dir.into(),
        _ => return Err("사용법: [--data-dir <폴더>]".into()),
    };
    std::path::absolute(&dir).map_err(|e| format!("데이터 폴더 경로가 올바르지 않습니다: {e}"))
}

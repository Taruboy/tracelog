//! TraceLog 뷰어. 필요할 때만 실행되고, 창을 닫으면 프로세스가 끝난다.
//!
//! 사용법: tracelog-viewer.exe [--data-dir <폴더>]

#![windows_subsystem = "windows"]

use std::path::PathBuf;
use tauri::{State, ipc::Response};
use tracelog_core::day;

/// 명령줄이 잘못되었으면 그 이유를 화면에 보여 준다.
type DataDir = Result<PathBuf, String>;

#[tauri::command(async)]
fn list_days(dir: State<DataDir>) -> Result<Vec<String>, String> {
    day::list(dir.as_ref().map_err(Clone::clone)?).map_err(|e| e.to_string())
}

/// JSON 길이(u32), 4바이트 단위로 채운 JSON, 이벤트 묶음을 한 번에 넘긴다.
#[tauri::command(async)]
fn load_day(dir: State<DataDir>, date: &str) -> Result<Response, String> {
    let day = day::load(dir.as_ref().map_err(Clone::clone)?, date).map_err(|e| e.to_string())?;
    let mut json = serde_json::to_vec(&day).map_err(|e| e.to_string())?;
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut out = (json.len() as u32).to_le_bytes().to_vec();
    out.append(&mut json);
    out.append(&mut day.packed_events());
    Ok(Response::new(out))
}

fn main() {
    tauri::Builder::default()
        .manage::<DataDir>(tracelog_core::data_dir_from_args())
        .invoke_handler(tauri::generate_handler![list_days, load_day])
        .run(tauri::generate_context!())
        .expect("뷰어를 시작하지 못했습니다");
}

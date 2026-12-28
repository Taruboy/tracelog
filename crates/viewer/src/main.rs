//! TraceLog 뷰어. 필요할 때만 실행되고, 창을 닫으면 프로세스가 끝난다.
//!
//! 사용법: tracelog-viewer.exe [--data-dir <폴더>]

#![windows_subsystem = "windows"]

use std::{fs, path::PathBuf, sync::Mutex};
use tauri::{
    Manager, State, WebviewWindow,
    ipc::{InvokeBody, Request, Response},
};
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

/// 사용자가 저장 창에서 고른 경로. 화면 쪽 코드가 임의의 경로에 쓰지 못하도록 여기에만 둔다.
#[derive(Default)]
struct SaveTo(Mutex<Option<PathBuf>>);

/// 저장할 곳을 묻고 고른 파일 이름을 돌려준다. 취소하면 `None`.
#[tauri::command(async)]
fn pick_png(window: WebviewWindow, to: State<SaveTo>, name: &str) -> Option<String> {
    let mut dialog = rfd::FileDialog::new()
        .set_parent(&window)
        .set_title("포스터 저장")
        .set_file_name(name)
        .add_filter("PNG 이미지", &["png"]);
    if let Ok(pictures) = window.path().picture_dir() {
        dialog = dialog.set_directory(pictures);
    }
    let path = dialog.save_file()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    *to.0.lock().unwrap() = Some(path);
    Some(name)
}

/// 요청 본문의 PNG를 방금 고른 경로에 쓴다.
#[tauri::command(async)]
fn write_png(to: State<SaveTo>, request: Request) -> Result<(), String> {
    let InvokeBody::Raw(png) = request.body() else {
        return Err("PNG 데이터가 아닙니다.".into());
    };
    let path = to.0.lock().unwrap().take();
    let path = path.ok_or("저장할 곳을 고르지 않았습니다.")?;
    fs::write(path, png).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .manage::<DataDir>(tracelog_core::data_dir_from_args())
        .manage(SaveTo::default())
        .invoke_handler(tauri::generate_handler![
            list_days, load_day, pick_png, write_png
        ])
        .run(tauri::generate_context!())
        .expect("뷰어를 시작하지 못했습니다");
}

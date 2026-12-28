//! 로그인할 때 자동으로 실행할지. 현재 사용자의 Run 키에만 쓴다.

use std::{ffi::c_void, path::Path};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
            RegGetValueW, RegSetKeyValueW,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// 작업 관리자에서 끈 항목이 기록되는 곳. 첫 바이트가 홀수면 꺼진 것이다.
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: PCWSTR = w!("TraceLog");
/// Run 키가 받는 명령줄의 최대 길이.
const MAX_COMMAND: usize = 260;

/// 지금과 같은 실행 파일, 같은 데이터 폴더로 등록되어 있고 작업 관리자에서 끄지 않았는지.
pub fn enabled(data_dir: &Path) -> bool {
    let mut value = [0u16; MAX_COMMAND + 1];
    let mut size = size_of_val(&value) as u32;
    let registered = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut size),
        )
    } == ERROR_SUCCESS;
    let len = value.iter().position(|&c| c == 0).unwrap_or(0);
    registered
        && !turned_off_in_task_manager()
        && command(data_dir).is_ok_and(|c| c == String::from_utf16_lossy(&value[..len]))
}

fn turned_off_in_task_manager() -> bool {
    let mut state = [0u8; 12];
    let mut size = state.len() as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            NAME,
            RRF_RT_REG_BINARY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut size),
        )
    } == ERROR_SUCCESS;
    found && state[0] % 2 == 1
}

pub fn toggle(data_dir: &Path) -> Result<(), String> {
    if enabled(data_dir) {
        return delete(RUN);
    }
    let command = HSTRING::from(command(data_dir)?);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            REG_SZ.0,
            Some(command.as_ptr().cast::<c_void>()),
            (command.len() as u32 + 1) * 2, // 끝의 0까지
        )
    }
    .ok()
    .map_err(|e| e.to_string())?;
    // 작업 관리자에서 꺼 두었던 표시가 남아 있으면 등록해도 실행되지 않는다.
    delete(APPROVED)
}

fn delete(key: PCWSTR) -> Result<(), String> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        result => result.ok().map_err(|e| e.to_string()),
    }
}

/// 데이터 폴더를 직접 지정해 실행했다면 자동 실행에서도 같은 폴더를 쓴다.
fn command(data_dir: &Path) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let custom = std::env::args_os().len() > 1;
    command_line(&exe, custom.then_some(data_dir))
}

fn command_line(exe: &Path, data_dir: Option<&Path>) -> Result<String, String> {
    let mut line = format!("\"{}\"", exe.display());
    if let Some(dir) = data_dir {
        let dir = dir.display().to_string();
        // `D:\`처럼 끝나는 경로는 닫는 따옴표를 무효로 만들지 않도록 역슬래시를 한 번 더 쓴다.
        let guard = if dir.ends_with('\\') { "\\" } else { "" };
        line += &format!(" --data-dir \"{dir}{guard}\"");
    }
    if line.encode_utf16().count() > MAX_COMMAND {
        return Err(format!(
            "실행 파일이나 데이터 폴더의 경로가 너무 깁니다. 합쳐서 {MAX_COMMAND}자를 넘을 수 없습니다."
        ));
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(exe: &str, dir: Option<&str>) -> Result<String, String> {
        command_line(Path::new(exe), dir.map(Path::new))
    }

    #[test]
    fn paths_with_spaces_are_quoted() {
        assert_eq!(
            line(r"C:\Program Files\TraceLog\tracelog.exe", None).unwrap(),
            r#""C:\Program Files\TraceLog\tracelog.exe""#
        );
        assert_eq!(
            line(r"C:\a\tracelog.exe", Some(r"D:\my data")).unwrap(),
            r#""C:\a\tracelog.exe" --data-dir "D:\my data""#
        );
    }

    #[test]
    fn trailing_backslash_does_not_escape_the_closing_quote() {
        assert_eq!(
            line(r"C:\a\tracelog.exe", Some(r"D:\")).unwrap(),
            r#""C:\a\tracelog.exe" --data-dir "D:\\""#
        );
    }

    #[test]
    fn command_longer_than_the_run_key_accepts_is_an_error() {
        let long = format!(r"C:\{}\tracelog.exe", "x".repeat(250));
        assert!(line(&long, None).is_err());
    }
}

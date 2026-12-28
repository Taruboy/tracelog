//! 실행 파일 아이콘의 대표 색.
//!
//! 셸의 아이콘 함수(SHGetFileInfo 등)는 셸 확장을 이 프로세스에 로드하므로 쓰지 않는다.

use tracelog_core::apps::dominant_color;
use windows::Win32::{
    Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    },
    UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW},
};

const SIZE: i32 = 32;

/// 아이콘이 없거나 읽을 수 없으면 `None`. 뷰어가 대신 쓸 색을 고른다.
pub fn color(exe_path: &str) -> Option<String> {
    let mut path = [0u16; 260];
    for (i, unit) in exe_path.encode_utf16().enumerate() {
        *path[..259].get_mut(i)? = unit; // API가 받는 길이를 넘는 경로는 포기한다
    }
    let mut icon = [HICON::default()];
    unsafe {
        PrivateExtractIconsW(&path, 0, SIZE, SIZE, Some(&mut icon), None, 0);
        let [icon] = icon;
        if icon.is_invalid() {
            return None;
        }
        let pixels = pixels(icon);
        let _ = DestroyIcon(icon);
        dominant_color(&pixels?)
    }
}

unsafe fn pixels(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
        let mut format = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE,
                biHeight: -SIZE,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // 흑백 아이콘은 hbmColor가 없어 0줄이 읽힌다.
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            info.hbmColor,
            0,
            SIZE as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut format,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        (lines > 0).then_some(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::color;

    #[test]
    fn reads_a_real_icon_and_survives_files_without_one() {
        let windir = std::env::var("SystemRoot").unwrap();
        let found = color(&format!(r"{windir}\explorer.exe")).unwrap();
        assert!(found.len() == 7 && found.starts_with('#'), "{found}");
        assert_eq!(color(&format!(r"{windir}\win.ini")), None);
        assert_eq!(color(&format!(r"C:\{}\a.exe", "x".repeat(300))), None);
    }
}

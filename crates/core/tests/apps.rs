mod common;
use common::TempDir;
use std::fs;
use tracelog_core::apps::{Apps, dominant_color};

#[test]
fn ids_start_after_reserved_and_survive_reload() {
    let d = TempDir::new();
    let mut a = Apps::load(&d.0).unwrap();
    assert_eq!(a.id_for("Code.exe", || None), 2);
    assert_eq!(a.id_for("chrome.exe", || None), 3);
    a.save().unwrap();

    let mut b = Apps::load(&d.0).unwrap();
    assert_eq!(b.id_for("chrome.exe", || None), 3);
    assert_eq!(b.id_for("new.exe", || None), 4);
}

#[test]
fn exe_names_match_case_insensitively() {
    let d = TempDir::new();
    let mut a = Apps::load(&d.0).unwrap();
    assert_eq!(a.id_for("Code.exe", || None), a.id_for("CODE.EXE", || None));
}

#[test]
fn json_has_the_documented_fields() {
    let d = TempDir::new();
    let mut a = Apps::load(&d.0).unwrap();
    a.id_for("Code.exe", || None);
    a.save().unwrap();
    let v: serde_json::Value =
        serde_json::from_slice(&fs::read(d.0.join("apps.json")).unwrap()).unwrap();
    assert_eq!(
        v,
        serde_json::json!([{"id": 2, "exe_name": "Code.exe", "display_name": "Code", "color_hex": null}])
    );
}

#[test]
fn corrupt_file_is_an_error_and_is_left_untouched() {
    // 새로 시작하면 기존 타임라인의 ID가 다른 앱을 가리키게 된다.
    let d = TempDir::new();
    fs::write(d.0.join("apps.json"), b"{broken").unwrap();
    assert!(Apps::load(&d.0).is_err());
    assert_eq!(fs::read(d.0.join("apps.json")).unwrap(), b"{broken");
}

#[test]
fn color_is_looked_up_once_per_run_and_kept_forever() {
    let d = TempDir::new();
    let blue = || Some("#0078D4".to_owned());
    let mut a = Apps::load(&d.0).unwrap();
    a.id_for("Code.exe", blue);
    a.id_for("Code.exe", || panic!("색을 이미 안다"));
    a.id_for("plain.exe", || None);
    a.id_for("plain.exe", || panic!("이번 실행에서 이미 실패했다"));
    a.save().unwrap();

    // 0.2.0까지의 기록처럼 색이 비어 있으면 다음 실행에서 한 번 더 찾아 채운다.
    let mut b = Apps::load(&d.0).unwrap();
    b.id_for("Code.exe", || panic!("저장된 색이 있다"));
    b.id_for("plain.exe", || Some("#112233".to_owned()));
    b.save().unwrap();
    let json = fs::read_to_string(d.0.join("apps.json")).unwrap();
    assert!(json.contains("#0078D4") && json.contains("#112233"));
}

/// (개수, [파랑, 초록, 빨강, 알파])를 이어 붙인다.
fn pixels(parts: &[(usize, [u8; 4])]) -> Vec<u8> {
    parts.iter().flat_map(|(n, p)| p.repeat(*n)).collect()
}

#[test]
fn dominant_color_ignores_white_black_and_transparent_pixels() {
    let icon = pixels(&[
        (500, [255, 255, 255, 255]),
        (300, [0, 0, 0, 255]),
        (400, [0, 255, 0, 0]), // 투명한 초록
        (200, [0xD4, 0x78, 0x00, 255]),
    ]);
    assert_eq!(dominant_color(&icon).as_deref(), Some("#0078D4"));
}

#[test]
fn dominant_color_joins_reds_on_both_sides_of_the_hue_circle() {
    // 빨강은 색상환의 0도에 걸쳐 있어, 따로 세면 더 적은 파랑에 진다.
    let icon = pixels(&[
        (60, [20, 0, 255, 255]),
        (60, [0, 20, 255, 255]),
        (100, [255, 0, 0, 255]),
    ]);
    assert_eq!(dominant_color(&icon).as_deref(), Some("#FF0A0A"));
}

#[test]
fn dominant_color_of_a_gray_icon_is_its_average() {
    let icon = pixels(&[(100, [40, 40, 40, 255]), (100, [80, 80, 80, 255])]);
    assert_eq!(dominant_color(&icon).as_deref(), Some("#3C3C3C"));
}

#[test]
fn a_few_colored_pixels_do_not_color_a_gray_icon() {
    let icon = pixels(&[(995, [60, 60, 60, 255]), (5, [0, 0, 255, 255])]);
    assert_eq!(dominant_color(&icon).as_deref(), Some("#3D3C3C"));
}

#[test]
fn icon_without_alpha_channel_is_read_as_opaque() {
    let icon = pixels(&[(100, [0xD4, 0x78, 0x00, 0]), (50, [0, 0, 0, 0])]);
    assert_eq!(dominant_color(&icon).as_deref(), Some("#0078D4"));
}

#[test]
fn empty_icon_has_no_color() {
    assert_eq!(dominant_color(&[]), None);
}

#[test]
fn neighboring_colors_are_not_blended_into_one_the_icon_does_not_have() {
    // 크롬 아이콘의 빨강과 노랑
    let icon = pixels(&[
        (200, [0x35, 0x43, 0xEA, 255]),
        (100, [0x05, 0xBC, 0xFB, 255]),
    ]);
    assert_eq!(dominant_color(&icon).as_deref(), Some("#EA4335"));
}

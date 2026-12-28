mod common;
use common::TempDir;
use std::fs;
use tracelog_core::apps::Apps;

#[test]
fn ids_start_after_reserved_and_survive_reload() {
    let d = TempDir::new();
    let mut a = Apps::load(&d.0).unwrap();
    assert_eq!(a.id_for("Code.exe"), 2);
    assert_eq!(a.id_for("chrome.exe"), 3);
    a.save().unwrap();

    let mut b = Apps::load(&d.0).unwrap();
    assert_eq!(b.id_for("chrome.exe"), 3);
    assert_eq!(b.id_for("new.exe"), 4);
}

#[test]
fn exe_names_match_case_insensitively() {
    let d = TempDir::new();
    let mut a = Apps::load(&d.0).unwrap();
    assert_eq!(a.id_for("Code.exe"), a.id_for("CODE.EXE"));
}

#[test]
fn json_has_the_documented_fields() {
    let d = TempDir::new();
    let mut a = Apps::load(&d.0).unwrap();
    a.id_for("Code.exe");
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

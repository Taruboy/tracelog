mod common;
use common::TempDir;
use std::fs;
use tracelog_core::{
    apps::Apps,
    day::{self, Day},
    format::Kind,
    recorder::*,
};

const DATE: &str = "2026-12-28";
/// 2026-12-28 09:00:00 KST
const T0: i64 = 1_798_416_000_000;
const H9: u32 = 9 * 3_600_000;
const MIN: i64 = 60_000;
/// 배율 100%에서 96픽셀은 1인치다.
const SCREEN: Screen = Screen {
    x: 0,
    y: 0,
    w: 1921,
    h: 1081,
    scale_pct: 100,
};

fn at(ms: i64) -> Stamp {
    Stamp {
        unix_ms: T0 + ms,
        utc_offset_min: 540,
    }
}

/// Code.exe(2), chrome.exe(3)를 등록하고 `f`로 기록한 하루를 읽는다.
fn record(f: impl FnOnce(&mut Recorder)) -> Day {
    let d = TempDir::new();
    let mut apps = Apps::load(&d.0).unwrap();
    apps.id_for("Code.exe", || None);
    apps.id_for("chrome.exe", || None);
    apps.save().unwrap();
    let mut r = Recorder::new(d.0.clone(), SCREEN, at(0));
    f(&mut r);
    r.flush().unwrap();
    day::load(&d.0, DATE).unwrap()
}
/// 자리비움으로 판정되지 않게 시간을 흘려보낸다.
fn pass(r: &mut Recorder, from: i64, to: i64) {
    for t in (from..=to).step_by(20_000) {
        r.tick(at(t), Some(T0 + t));
    }
}

#[test]
fn active_time_is_split_by_app_and_excludes_idle() {
    let day = record(|r| {
        r.focus(at(0), 2);
        r.click(at(0), Button::Left, 0, 0);
        pass(r, 0, 10 * MIN);
        r.focus(at(10 * MIN), 3);
        pass(r, 10 * MIN, 14 * MIN);
        r.pause(at(14 * MIN));
        r.click(at(40 * MIN), Button::Left, 0, 0);
        r.focus(at(40 * MIN), 2);
        pass(r, 40 * MIN, 41 * MIN);
        r.pause(at(41 * MIN));
    });
    assert_eq!(i64::from(day.active_ms), 15 * MIN);
    let apps: Vec<_> = day
        .apps
        .iter()
        .map(|a| (a.name.as_str(), i64::from(a.ms)))
        .collect();
    assert_eq!(apps, [("Code", 11 * MIN), ("chrome", 4 * MIN)]);
}

#[test]
fn hours_split_focus_at_the_boundary_and_skip_empty_ones() {
    let day = record(|r| {
        r.focus(at(50 * MIN), 2);
        r.click(at(50 * MIN), Button::Left, 0, 0);
        pass(r, 50 * MIN, 70 * MIN);
        r.click(at(70 * MIN), Button::Left, 0, 0);
        r.pause(at(70 * MIN));
        r.focus(at(200 * MIN), 2);
        r.click(at(200 * MIN), Button::Left, 0, 0);
        r.pause(at(201 * MIN));
    });
    let hours: Vec<_> = day
        .hours
        .iter()
        .map(|h| (h.hour, i64::from(h.active_ms)))
        .collect();
    assert_eq!(hours, [(9, 10 * MIN), (10, 10 * MIN), (12, MIN)]);
    let ten = H9 + 3_600_000;
    assert_eq!(day.hours[1].focus, [(ten, ten + 600_000, 2)]);
}

#[test]
fn an_open_last_span_ends_at_the_last_event() {
    // 오늘 기록을 보는 중이라 마지막 앱이 아직 닫히지 않았다.
    let day = record(|r| {
        r.focus(at(0), 2);
        pass(r, 0, 2 * MIN);
        r.click(at(2 * MIN), Button::Left, 0, 0);
    });
    assert_eq!(i64::from(day.active_ms), 2 * MIN);
}

#[test]
fn distance_is_converted_from_pixels_to_meters() {
    let day = record(|r| {
        r.mouse_move(at(0), 0, 0);
        r.mouse_move(at(100), 960, 0);
        r.click(at(200), Button::Left, 960, 960);
    });
    assert!(
        (day.distance_m - 20.0 * 0.0254).abs() < 1e-4,
        "{}",
        day.distance_m
    );
}

#[test]
fn jumps_after_a_pause_do_not_count_as_distance() {
    let day = record(|r| {
        r.mouse_move(at(0), 0, 0);
        r.mouse_move(at(1000), 1900, 1000);
    });
    assert_eq!(day.distance_m, 0.0);
}

#[test]
fn keys_are_totalled_and_placed_in_the_minute_they_were_typed() {
    let day = record(|r| {
        r.key(at(57_000), Zone::LeftAlpha); // 창이 정확히 09:01:00에 끝난다
        r.key(at(57_500), Zone::RightAlpha);
        r.key(at(5 * MIN), Zone::SpaceEnter);
        r.pause(at(6 * MIN));
    });
    assert_eq!(day.keys, 3);
    let kpm = &day.hours[0].kpm;
    assert_eq!((kpm.len(), kpm[0], kpm[1], kpm[5]), (60, 2, 0, 1));
}

#[test]
fn bursts_need_15_keys_in_one_window_and_sit_at_the_cursor() {
    let day = record(|r| {
        r.mouse_move(at(0), 1920, 0);
        for i in 0..14 {
            r.key(at(1000 + i * 100), Zone::LeftAlpha);
        }
        for i in 0..15 {
            let zone = if i % 2 == 0 {
                Zone::LeftAlpha
            } else {
                Zone::RightAlpha
            };
            r.key(at(10_000 + i * 100), zone);
        }
        r.pause(at(20_000));
    });
    let b: Vec<_> = day.hours[0]
        .bursts
        .iter()
        .map(|b| (b.t_ms, b.x, b.y, b.keys))
        .collect();
    assert_eq!(b, [(H9 + 13_000, 65535, 0, 15)]);
}

#[test]
fn events_carry_the_app_in_use_and_leave_out_keys() {
    let day = record(|r| {
        r.focus(at(0), 2);
        r.click(at(500), Button::Left, 0, 0);
        r.key(at(600), Zone::LeftAlpha);
        r.focus(at(5000), 3);
        r.scroll(at(5500), Scroll::Down, 0, 0);
        r.pause(at(6000));
    });
    let e: Vec<_> = day
        .events
        .iter()
        .map(|e| (e.t_ms - H9, e.kind, e.meta, e.app))
        .collect();
    assert_eq!(
        e,
        [
            (500, Kind::Screen, 20, 2),
            (500, Kind::LClick, 0, 2),
            (5500, Kind::Scroll, 1, 3)
        ]
    );
}

#[test]
fn packed_events_are_12_bytes_each() {
    let day = record(|r| {
        r.focus(at(0), 2);
        r.click(at(1), Button::Right, 1920, 0);
    });
    let b = day.packed_events();
    assert_eq!(b.len(), 24);
    let t = (H9 + 1).to_le_bytes();
    assert_eq!(
        b[12..],
        [
            t[0],
            t[1],
            t[2],
            t[3],
            255,
            255,
            0,
            0,
            2,
            0,
            Kind::RClick as u8,
            0
        ]
    );
}

#[test]
fn days_are_listed_in_order_without_unrelated_folders() {
    let d = TempDir::new();
    for (dir, file) in [
        ("2026-12-29", "slot_00.bin"),
        ("2026-12-01", "slot_09.bin"),
        ("2026-12-02", "focus_timeline.bin"), // 입력이 없던 날
        ("backup-001", "slot_09.bin"),
    ] {
        fs::create_dir(d.0.join(dir)).unwrap();
        fs::write(d.0.join(dir).join(file), b"").unwrap();
    }
    assert_eq!(day::list(&d.0).unwrap(), ["2026-12-01", "2026-12-29"]);
    assert!(day::list(&d.0.join("missing")).unwrap().is_empty());
}

#[test]
fn only_plain_dates_can_be_loaded() {
    let d = TempDir::new();
    for date in [
        "..",
        "2026-12-2/",
        "../../../x",
        "2026-1-001",
        "",
        "2026-12-28",
    ] {
        assert!(day::load(&d.0, date).is_err(), "{date:?}");
    }
}

#[test]
fn a_damaged_hour_is_reported_not_hidden() {
    let d = TempDir::new();
    fs::create_dir(d.0.join(DATE)).unwrap();
    fs::write(
        d.0.join(DATE).join("slot_09.bin"),
        b"garbage garbage garbage",
    )
    .unwrap();
    let e = day::load(&d.0, DATE).unwrap_err().to_string();
    assert!(e.contains("slot_09.bin"), "{e}");
}

#[test]
fn each_aiming_motion_starts_at_the_origin_and_clicks_land_where_it_ended() {
    let day = record(|r| {
        r.focus(at(0), 2);
        r.aim(at(0), 100, 0, 960, 540);
        r.aim(at(50), 100, 0, 960, 540);
        r.click(at(60), Button::Left, 960, 540);
        r.aim(at(1000), 0, -100, 960, 540); // 쉬었다 움직이면 새 조준
    });
    let e: Vec<_> = day.events[1..] // 첫 이벤트는 화면 정보
        .iter()
        .map(|e| (e.t_ms - H9, e.kind, e.meta, e.x, e.y))
        .collect();
    let c = 32767;
    assert_eq!((e[0].1, e[0].2, e[0].3, e[0].4), (Kind::Aim, 1, c, c));
    assert_eq!((e[1].1, e[1].2, e[1].4), (Kind::Aim, 0, c));
    assert!(c < e[1].3 && e[1].3 < e[2].3, "{e:?}");
    assert_eq!((e[3].1, e[3].3, e[3].4), (Kind::LClick, e[2].3, c));
    assert_eq!(e[4], (1000, Kind::Aim, 1, c, c));
    assert!(e[5].3 == c && e[5].4 < c, "{e:?}");
    assert_eq!(e.len(), 6);
}

#[test]
fn aiming_never_reaches_the_screen_edge_and_is_not_counted_as_distance() {
    let day = record(|r| {
        r.mouse_move(at(0), 0, 0);
        for i in 0..200 {
            r.aim(at(20 + i * 20), 3000, 3000, 960, 540);
        }
        r.mouse_move(at(4100), 1920, 1080);
    });
    let aims = day.events.iter().filter(|e| e.kind == Kind::Aim);
    let far = aims.map(|e| e.x.max(e.y)).max().unwrap();
    assert!((50_000..65_000).contains(&far), "{far}");
    assert_eq!(day.distance_m, 0.0);
}

#[test]
fn engine_suffixes_are_left_out_of_app_names() {
    let d = TempDir::new();
    let mut apps = Apps::load(&d.0).unwrap();
    for exe in [
        "VALORANT-Win64-Shipping.exe",
        "Game-WinGDK-Shipping.exe",
        "Shipping.exe",
    ] {
        apps.id_for(exe, || None);
    }
    apps.save().unwrap();
    let mut r = Recorder::new(d.0.clone(), SCREEN, at(0));
    for (i, id) in [2, 3, 4].into_iter().enumerate() {
        r.focus(at(i as i64 * 10_000), id);
        r.click(at(i as i64 * 10_000), Button::Left, 0, 0);
    }
    r.click(at(25_000), Button::Left, 0, 0);
    r.flush().unwrap();
    let day = day::load(&d.0, DATE).unwrap();
    let mut names: Vec<_> = day.apps.iter().map(|a| a.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Game", "Shipping", "VALORANT"]);
}

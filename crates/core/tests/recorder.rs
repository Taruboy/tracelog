mod common;
use common::TempDir;
use std::{fs, path::Path};
use tracelog_core::{
    format::{Kind, Slot, read_focus, read_slot},
    recorder::*,
};

const KST: i16 = 540;
/// 2026-12-28 09:00:00 KST
const T0: i64 = 1_798_416_000_000;
const SCREEN: Screen = Screen {
    x: 0,
    y: 0,
    w: 1920,
    h: 1080,
    scale_pct: 125,
};

fn at(ms: i64) -> Stamp {
    Stamp {
        unix_ms: T0 + ms,
        utc_offset_min: KST,
    }
}
fn secs(ms: i64) -> u32 {
    ((T0 + ms) / 1000) as u32
}
fn recorder(d: &TempDir) -> Recorder {
    Recorder::new(d.0.clone(), SCREEN, at(0))
}
fn slot(d: &Path, name: &str) -> Slot {
    read_slot(&fs::read(d.join(name)).unwrap()).unwrap()
}
fn slot9(d: &TempDir) -> Slot {
    slot(&d.0, "2026-12-28/slot_09.bin")
}
fn focus(d: &TempDir, day: &str) -> Vec<(u32, u16)> {
    read_focus(&fs::read(d.0.join(day).join("focus_timeline.bin")).unwrap())
}
/// (시작 기준 ms, 종류, meta, x, y), 화면 이벤트는 제외.
fn input(s: &Slot) -> Vec<(i64, Kind, u8, u16, u16)> {
    s.events
        .iter()
        .filter(|(_, e)| e.kind != Kind::Screen)
        .map(|(t, e)| (t - T0, e.kind, e.meta, e.x, e.y))
        .collect()
}

// ---- 파일 형식 ----

#[test]
fn slot_file_is_a_16_byte_header_plus_8_byte_events() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.click(at(1000), Button::Left, 0, 0);
    r.flush().unwrap();
    let raw = fs::read(d.0.join("2026-12-28/slot_09.bin")).unwrap();
    assert_eq!(&raw[..5], b"TLOG\x01");
    assert_eq!(raw.len(), 16 + 8 * 3); // Sync, Screen, LClick
    let s = read_slot(&raw).unwrap();
    assert_eq!((s.start_unix, s.utc_offset_min), (T0 / 1000, KST));
}

#[test]
fn screen_event_carries_size_and_scale() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.click(at(0), Button::Left, 0, 0);
    r.flush().unwrap();
    let e = slot9(&d).events[0].1;
    assert_eq!((e.kind, e.meta, e.x, e.y), (Kind::Screen, 25, 1920, 1080)); // 125% / 5
}

#[test]
fn non_tracelog_file_is_rejected() {
    assert!(read_slot(b"not a tracelog file!").is_err());
    assert!(read_slot(b"").is_err());
}

#[test]
fn gaps_over_65_seconds_keep_exact_time() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.click(at(10), Button::Left, 0, 0);
    r.click(at(200_010), Button::Right, 0, 0);
    r.flush().unwrap();
    let t: Vec<_> = input(&slot9(&d)).iter().map(|e| (e.0, e.1)).collect();
    assert_eq!(t, [(10, Kind::LClick), (200_010, Kind::RClick)]);
}

#[test]
fn clock_moving_backwards_keeps_exact_time() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.click(at(50_000), Button::Left, 0, 0);
    r.click(at(20_000), Button::Left, 0, 0);
    r.flush().unwrap();
    let t: Vec<_> = input(&slot9(&d)).iter().map(|e| e.0).collect();
    assert_eq!(t, [50_000, 20_000]);
}

#[test]
fn restart_appends_after_dropping_a_torn_record() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.click(at(10), Button::Left, 0, 0);
    r.flush().unwrap();
    let p = d.0.join("2026-12-28/slot_09.bin");
    let mut raw = fs::read(&p).unwrap();
    raw.extend([1, 2, 3]);
    fs::write(&p, raw).unwrap();

    let mut r = Recorder::new(d.0.clone(), SCREEN, at(5000));
    r.click(at(5000), Button::Right, 0, 0);
    r.flush().unwrap();
    let t: Vec<_> = input(&slot9(&d)).iter().map(|e| (e.0, e.1)).collect();
    assert_eq!(t, [(10, Kind::LClick), (5000, Kind::RClick)]);
}

// ---- 마우스 ----

#[test]
fn coordinates_are_normalized_over_the_virtual_screen() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    // 주 모니터 왼쪽에 보조 모니터가 있으면 원점이 음수다.
    r.set_screen(
        at(0),
        Screen {
            x: -1920,
            y: 0,
            w: 3840,
            h: 1080,
            scale_pct: 100,
        },
    );
    r.click(at(0), Button::Left, -1920, 0);
    r.click(at(1), Button::Left, 1919, 1079);
    r.click(at(2), Button::Left, 9999, -50); // 화면 밖은 가장자리로
    r.flush().unwrap();
    let xy: Vec<_> = input(&slot9(&d)).iter().map(|e| (e.3, e.4)).collect();
    assert_eq!(xy, [(0, 0), (65535, 65535), (65535, 0)]);
}

#[test]
fn moves_are_downsampled() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.mouse_move(at(0), 100, 100); // 첫 위치
    r.mouse_move(at(10), 200, 100); // 16ms 미만
    r.mouse_move(at(16), 200, 100); // 16ms, 8px 이상
    r.mouse_move(at(36), 203, 100); // 40ms 미만, 8px 미만
    r.mouse_move(at(56), 203, 100); // 40ms, 위치 바뀜
    r.mouse_move(at(500), 203, 100); // 제자리
    r.flush().unwrap();
    let t: Vec<_> = input(&slot9(&d)).iter().map(|e| e.0).collect();
    assert_eq!(t, [0, 16, 56]);
}

#[test]
fn move_due_only_after_the_minimum_interval() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    assert!(r.move_due(at(0)));
    r.mouse_move(at(0), 1, 1);
    assert!(!r.move_due(at(15)));
    assert!(r.move_due(at(16)));
    assert!(r.move_due(at(-5000))); // 시계가 뒤로 가도 멈추지 않는다
}

#[test]
fn a_1000hz_minute_of_constant_motion_stays_within_budget() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    for ms in 0..60_000 {
        r.mouse_move(at(ms), (ms * 4 % 1900) as i32, 500);
    }
    r.flush().unwrap();
    let len = fs::metadata(d.0.join("2026-12-28/slot_09.bin"))
        .unwrap()
        .len();
    assert!(len <= 30_100, "{len} bytes/min"); // 초당 62.5건
}

#[test]
fn clicks_and_scrolls_are_recorded_immediately() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.click(at(0), Button::Left, 0, 0);
    r.click(at(1), Button::Right, 0, 0);
    r.click(at(2), Button::Middle, 0, 0);
    r.scroll(at(3), Scroll::Up, 0, 0);
    r.scroll(at(3), Scroll::Right, 0, 0);
    r.flush().unwrap();
    let k: Vec<_> = input(&slot9(&d)).iter().map(|e| (e.1, e.2)).collect();
    assert_eq!(
        k,
        [
            (Kind::LClick, 0),
            (Kind::RClick, 0),
            (Kind::MClick, 0),
            (Kind::Scroll, 0),
            (Kind::Scroll, 3)
        ]
    );
}

// ---- 키보드 ----

#[test]
fn keys_become_order_free_counts_per_3_seconds() {
    let run = |order: &[Zone]| {
        let d = TempDir::new();
        let mut r = recorder(&d);
        for (i, z) in order.iter().enumerate() {
            r.key(at(i as i64 * 100), *z);
        }
        r.tick(at(20_000), Some(T0));
        r.flush().unwrap();
        fs::read(d.0.join("2026-12-28/slot_09.bin")).unwrap()
    };
    use Zone::*;
    let a = run(&[LeftAlpha, RightAlpha, LeftAlpha, SpaceEnter]);
    let b = run(&[SpaceEnter, LeftAlpha, LeftAlpha, RightAlpha]);
    assert_eq!(a, b, "저장된 바이트에서 입력 순서를 구분할 수 없어야 한다");

    let e: Vec<_> = input(&read_slot(&a).unwrap());
    assert_eq!(
        e,
        [
            (3000, Kind::KeyZone, 0, 2, 0),
            (3000, Kind::KeyZone, 1, 1, 0),
            (3000, Kind::KeyZone, 3, 1, 0)
        ]
    );
}

#[test]
fn a_later_event_closes_the_key_window_at_its_own_end() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.key(at(0), Zone::LeftAlpha);
    r.click(at(7000), Button::Left, 0, 0);
    r.key(at(7100), Zone::LeftAlpha);
    r.pause(at(8000));
    r.flush().unwrap();
    let t: Vec<_> = input(&slot9(&d)).iter().map(|e| (e.0, e.1)).collect();
    assert_eq!(
        t,
        [
            (3000, Kind::KeyZone),
            (7000, Kind::LClick),
            (8000, Kind::KeyZone)
        ]
    );
}

#[test]
fn plain_flush_does_not_split_an_open_key_window() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.key(at(0), Zone::LeftAlpha);
    r.flush().unwrap();
    r.key(at(100), Zone::LeftAlpha);
    r.pause(at(4000));
    r.flush().unwrap();
    assert_eq!(input(&slot9(&d)), [(3000, Kind::KeyZone, 0, 2, 0)]);
}

// ---- 시간 경계 ----

#[test]
fn a_new_hour_starts_a_new_file_and_keeps_keys_in_the_old_one() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.key(at(3_599_500), Zone::LeftAlpha);
    r.click(at(3_600_005), Button::Left, 0, 0);
    r.flush().unwrap();
    assert_eq!(input(&slot9(&d)), [(3_599_999, Kind::KeyZone, 0, 1, 0)]);
    let ten = slot(&d.0, "2026-12-28/slot_10.bin");
    assert_eq!(ten.start_unix, T0 / 1000 + 3600);
    assert_eq!(ten.events[0].1.kind, Kind::Screen);
    assert_eq!(input(&ten)[0].0, 3_600_005);
}

#[test]
fn midnight_carries_the_current_app_into_the_new_day() {
    let d = TempDir::new();
    let midnight = 15 * 3_600_000;
    let mut r = Recorder::new(d.0.clone(), SCREEN, at(midnight - 5000));
    r.focus(at(midnight - 5000), 7);
    r.tick(at(midnight + 4000), Some(T0 + midnight));
    r.flush().unwrap();
    assert_eq!(focus(&d, "2026-12-28"), [(secs(midnight - 5000), 7)]);
    assert_eq!(focus(&d, "2026-12-29"), [(secs(midnight), 7)]);
}

#[test]
fn idle_days_create_no_folder() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.focus(at(0), 7);
    r.pause(at(1000));
    r.tick(at(20 * 3_600_000), None);
    r.flush().unwrap();
    assert!(!d.0.join("2026-12-29").exists());
}

// ---- 활성 앱과 자리비움 ----

#[test]
fn focus_records_only_changes() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.focus(at(0), 2);
    r.focus(at(1000), 2);
    r.focus(at(2000), 3);
    r.flush().unwrap();
    assert_eq!(focus(&d, "2026-12-28"), [(secs(0), 2), (secs(2000), 3)]);
}

#[test]
fn idle_is_backdated_to_the_last_input_and_ends_on_input() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.focus(at(0), 2);
    for t in (20_000..=200_000).step_by(20_000) {
        r.tick(at(t), Some(T0 + 10_000));
    }
    r.focus(at(210_000), 3); // 자리비움 중 팝업이 포커스를 가져감
    r.click(at(220_000), Button::Left, 0, 0);
    r.flush().unwrap();
    assert_eq!(
        focus(&d, "2026-12-28"),
        [(secs(0), 2), (secs(10_000), 0), (secs(220_000), 3)]
    );
}

#[test]
fn idle_ends_on_tick_when_input_is_only_visible_to_the_system() {
    // 관리자 권한 앱을 쓰는 동안에는 Raw Input이 오지 않는다.
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.focus(at(0), 2);
    r.pause(at(10_000));
    r.tick(at(20_000), Some(T0 + 10_000)); // 멈추기 직전의 입력으로는 깨어나지 않는다
    r.tick(at(40_000), Some(T0 + 39_000));
    r.flush().unwrap();
    assert_eq!(
        focus(&d, "2026-12-28"),
        [(secs(0), 2), (secs(10_000), 0), (secs(40_000), 2)]
    );
}

#[test]
fn unannounced_sleep_becomes_idle() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.focus(at(0), 2);
    r.tick(at(20_000), Some(T0 + 20_000));
    r.click(at(1_800_000), Button::Left, 0, 0); // 알림 없이 30분 절전
    r.flush().unwrap();
    assert_eq!(
        focus(&d, "2026-12-28"),
        [(secs(0), 2), (secs(20_000), 0), (secs(1_800_000), 2)]
    );
}

#[test]
fn a_crashed_session_is_closed_at_its_last_write() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    r.focus(at(0), 2);
    r.flush().unwrap();
    let p = d.0.join("2026-12-28/focus_timeline.bin");
    let mtime = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs(90_000) as u64);
    fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(mtime)
        .unwrap();

    close_crashed_session(&d.0).unwrap();
    close_crashed_session(&d.0).unwrap(); // 두 번 실행해도 같다
    assert_eq!(focus(&d, "2026-12-28"), [(secs(0), 2), (secs(90_000), 0)]);
}

#[test]
fn closing_a_session_in_an_empty_folder_does_nothing() {
    let d = TempDir::new();
    close_crashed_session(&d.0).unwrap();
    close_crashed_session(&d.0.join("missing")).unwrap();
}

// ---- 저장 ----

#[test]
fn flush_is_due_when_old_or_large() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    assert!(!r.flush_due(at(600_000)));
    r.click(at(0), Button::Left, 0, 0);
    assert!(!r.flush_due(at(119_000)));
    assert!(r.flush_due(at(120_000)));
    for i in 0..4096 {
        r.click(at(i), Button::Left, 0, 0);
    }
    assert!(r.flush_due(at(4096)));
}

#[test]
fn failed_writes_are_retried_without_loss() {
    let d = TempDir::new();
    let day = d.0.join("2026-12-28");
    fs::write(&day, b"").unwrap(); // 폴더 자리에 파일이 있어 저장할 수 없다
    let mut r = recorder(&d);
    r.focus(at(0), 2);
    r.click(at(0), Button::Left, 0, 0);
    assert!(r.flush().is_err());
    r.click(at(100), Button::Right, 0, 0);
    fs::remove_file(&day).unwrap();
    r.flush().unwrap();
    r.flush().unwrap(); // 중복 저장하지 않는다
    assert_eq!(input(&slot9(&d)).len(), 2);
    assert_eq!(focus(&d, "2026-12-28").len(), 1);
}

#[test]
fn memory_is_bounded_while_the_disk_is_unavailable() {
    let d = TempDir::new();
    fs::write(d.0.join("2026-12-28"), b"").unwrap();
    let mut r = recorder(&d);
    for i in 0..200_000 {
        r.click(at(i), Button::Left, 0, 0);
    }
    assert!(r.pending_bytes() <= 256 * 1024 + 64);
}

// ---- 숨은 커서 ----

#[test]
fn hidden_cursor_movement_is_kept_as_raw_deltas_around_an_origin() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    let mut aim = |ms, dx, dy| r.aim(at(ms), dx, dy, 960, 540);
    assert!(aim(0, 3, -1));
    assert!(!aim(20, 2, 2)); // 느리고 짧으면 부르는 쪽이 더 모은다
    assert!(aim(24, 10, 0));
    assert!(aim(70, -1, 0));
    assert!(aim(100, 70_000, 0)); // i16을 넘으면 끝값
    r.flush().unwrap();
    let (ox, oy) = (32784, 32797); // 960/1919, 540/1079
    let got = input(&slot9(&d));
    assert_eq!(
        got,
        [
            (0, Kind::Aim, 1, ox, oy),
            (0, Kind::Aim, 0, 3, -1i16 as u16),
            (24, Kind::Aim, 0, 10, 0),
            (70, Kind::Aim, 0, -1i16 as u16, 0),
            (100, Kind::Aim, 0, i16::MAX as u16, 0),
        ]
    );
}

#[test]
fn the_origin_is_written_again_after_the_cursor_was_visible_or_the_day_changed() {
    let d = TempDir::new();
    let mut r = recorder(&d);
    let origins = |s: &Slot| {
        let aims = s.events.iter().filter(|(_, e)| e.kind == Kind::Aim);
        aims.filter(|(_, e)| e.meta == 1).count()
    };
    r.aim(at(0), 9, 0, 960, 540);
    r.aim(at(50), 9, 0, 960, 540);
    r.mouse_move(at(100), 5, 5);
    r.aim(at(150), 9, 0, 960, 540);
    let next_day = 15 * 3_600_000;
    r.aim(at(next_day), 9, 0, 960, 540);
    r.flush().unwrap();
    assert_eq!(origins(&slot9(&d)), 2);
    assert_eq!(origins(&slot(&d.0, "2026-12-29/slot_00.bin")), 1);
}

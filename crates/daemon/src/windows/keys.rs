//! 스캔코드를 구역으로 바꾸고, 자동 반복과 잘게 쪼개진 휠 입력을 정리한다.
//! 여기를 지나면 어떤 키였는지는 남지 않는다.

use tracelog_core::recorder::Zone;

/// 스캔코드(세트 1)의 물리적 위치에 따른 구역. 실제 키 입력이 아니면 `None`.
pub fn zone(make: u16, e0: bool) -> Option<Zone> {
    use Zone::*;
    Some(match (make, e0) {
        (0 | 0xFF, _) => return None,
        // 확장 키 앞뒤에 하드웨어가 끼워 넣는 가짜 Shift
        (0x2A | 0x36, true) => return None,
        (0x1C, _) | (0x39, false) => SpaceEnter,
        // Ctrl, Shift, Alt, CapsLock, Win, 한/영, 한자, 변환 키
        (0x1D | 0x38, _) | (0x2A | 0x36 | 0x3A, false) | (0x5B | 0x5C, true) => Modifier,
        (0x70..=0x72 | 0xF1 | 0xF2 | 0x79 | 0x7B, false) => Modifier,
        // 1~5, Q~T, A~G, `, Z~B, ISO 추가 키
        (0x02..=0x06 | 0x10..=0x14 | 0x1E..=0x22 | 0x29 | 0x2C..=0x30 | 0x56, false) => LeftAlpha,
        // 6~=, Y~], H~', \, N~/, 일본어 추가 키
        (0x07..=0x0D | 0x15..=0x1B | 0x23..=0x28 | 0x2B | 0x31..=0x35 | 0x73 | 0x7D, false) => {
            RightAlpha
        }
        // Esc, Tab, Backspace, F키, 방향키, 숫자패드, 미디어 키
        _ => NavFunc,
    })
}

/// 키를 누르고 있을 때의 자동 반복을 걸러 낸다.
/// 반복은 마지막에 누른 키에서만 생기므로 그 키 하나만 기억하고, 떼면 지운다.
#[derive(Default)]
pub struct KeyFilter {
    held: Option<(u16, bool)>,
}

impl KeyFilter {
    pub fn is_new_press(&mut self, make: u16, e0: bool, released: bool) -> bool {
        let key = Some((make, e0));
        if released {
            if self.held == key {
                self.held = None;
            }
            return false;
        }
        // 한/영, 한자 전용 키는 떼는 신호를 보내지 않는 키보드가 있어 기억하지 않는다.
        if matches!((make, e0), (0x71 | 0x72 | 0xF1 | 0xF2, false)) {
            self.held = None;
            return true;
        }
        std::mem::replace(&mut self.held, key) != key
    }
}

/// 고해상도 휠과 터치패드의 작은 값을 모아 휠 한 칸(120) 단위로 바꾼다.
#[derive(Default)]
pub struct Wheel {
    rest: i32,
}

impl Wheel {
    pub fn add(&mut self, delta: i16) -> i32 {
        let delta = i32::from(delta);
        if self.rest.signum() * delta.signum() < 0 {
            self.rest = 0;
        }
        self.rest += delta;
        let notches = self.rest / 120;
        self.rest %= 120;
        notches
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Zone::*;

    #[test]
    fn keys_map_to_zones_by_physical_position() {
        let cases = [
            (0x10, false, LeftAlpha),  // Q
            (0x30, false, LeftAlpha),  // B
            (0x06, false, LeftAlpha),  // 5
            (0x07, false, RightAlpha), // 6
            (0x15, false, RightAlpha), // Y
            (0x31, false, RightAlpha), // N
            (0x35, false, RightAlpha), // /
            (0x2A, false, Modifier),   // 왼쪽 Shift
            (0x38, true, Modifier),    // 오른쪽 Alt (한/영)
            (0x72, false, Modifier),   // 한/영 전용 키
            (0xF1, false, Modifier),   // 한자 전용 키
            (0x5B, true, Modifier),    // Win
            (0x39, false, SpaceEnter), // Space
            (0x1C, true, SpaceEnter),  // 숫자패드 Enter
            (0x0E, false, NavFunc),    // Backspace
            (0x3B, false, NavFunc),    // F1
            (0x48, true, NavFunc),     // ↑
            (0x35, true, NavFunc),     // 숫자패드 /
        ];
        for (make, e0, want) in cases {
            assert_eq!(zone(make, e0), Some(want), "{make:#x} e0={e0}");
        }
    }

    #[test]
    fn codes_that_are_not_real_presses_are_ignored() {
        // 스캔코드 없는 합성 입력, 키보드 오류 코드, 방향키에 딸려 오는 가짜 Shift
        for (make, e0) in [(0, false), (0xFF, false), (0x2A, true), (0x36, true)] {
            assert_eq!(zone(make, e0), None, "{make:#x} e0={e0}");
        }
    }

    #[test]
    fn auto_repeat_counts_once() {
        let mut f = KeyFilter::default();
        assert!(f.is_new_press(0x1E, false, false));
        assert!(!f.is_new_press(0x1E, false, false));
        assert!(!f.is_new_press(0x1E, false, true));
        assert!(f.is_new_press(0x1E, false, false));
    }

    #[test]
    fn overlapping_keys_each_count() {
        let mut f = KeyFilter::default();
        assert!(f.is_new_press(0x1E, false, false)); // A 누름
        assert!(f.is_new_press(0x1F, false, false)); // S 누름
        assert!(!f.is_new_press(0x1E, false, true)); // A 뗌
        assert!(!f.is_new_press(0x1F, false, false)); // S 반복
    }

    #[test]
    fn same_code_with_and_without_e0_are_different_keys() {
        let mut f = KeyFilter::default();
        assert!(f.is_new_press(0x1D, false, false));
        assert!(f.is_new_press(0x1D, true, false));
    }

    #[test]
    fn korean_keys_without_key_up_count_every_time() {
        let mut f = KeyFilter::default();
        for make in [0x72, 0x72, 0xF2, 0xF2, 0x71, 0x71] {
            assert!(f.is_new_press(make, false, false));
        }
    }

    #[test]
    fn wheel_reports_whole_notches() {
        let mut w = Wheel::default();
        assert_eq!(w.add(120), 1);
        assert_eq!(w.add(-240), -2);
        assert_eq!([w.add(50), w.add(50), w.add(50)], [0, 0, 1]); // 터치패드
        assert_eq!([w.add(-100), w.add(-20)], [0, -1]); // 방향을 바꾸면 남은 양은 버린다
    }
}

//! 뷰어 시험용 하루 기록을 만든다. 실제 기록기를 거치므로 저장 형식과 다운샘플링이 실제와 같다.
//! 사용법: cargo run --release --example mock -- <빈 데이터 폴더> <YYYY-MM-DD>

use std::{error::Error, f64::consts::TAU, fs, path::Path};
use tracelog_core::{
    apps::App,
    recorder::{Button, Recorder, Screen, Scroll, Stamp, Zone},
};

const SCREEN: Screen = Screen {
    x: 0,
    y: 0,
    w: 2560,
    h: 1440,
    scale_pct: 125,
};
const CODE: u16 = 2;
const CHROME: u16 = 3;
const TERMINAL: u16 = 4;
const FIGMA: u16 = 5;
const SLACK: u16 = 6;
const KAKAO: u16 = 7;
const SPOTIFY: u16 = 8;

/// 앱마다 다른 손의 습관.
struct Habit {
    /// 주로 머무는 곳 (화면 비율로 x, y, 퍼짐).
    spots: &'static [(f64, f64, f64)],
    typing: f64,
    scrolling: f64,
}

fn habit(app: u16) -> Habit {
    let (spots, typing, scrolling): (&[_], _, _) = match app {
        CODE => (
            &[(0.45, 0.42, 0.13), (0.09, 0.35, 0.05), (0.5, 0.85, 0.06)],
            0.5,
            0.2,
        ),
        CHROME => (
            &[(0.5, 0.5, 0.2), (0.3, 0.05, 0.12), (0.72, 0.4, 0.1)],
            0.1,
            0.55,
        ),
        TERMINAL => (&[(0.6, 0.78, 0.08)], 0.7, 0.1),
        FIGMA => (
            &[(0.5, 0.48, 0.16), (0.08, 0.3, 0.04), (0.92, 0.4, 0.04)],
            0.04,
            0.12,
        ),
        SLACK | KAKAO => (&[(0.4, 0.88, 0.06), (0.12, 0.4, 0.06)], 0.5, 0.2),
        _ => (&[(0.5, 0.9, 0.05)], 0.0, 0.1),
    };
    Habit {
        spots,
        typing,
        scrolling,
    }
}

/// (시작 분, 끝 분, 앱별 비중). 사이가 빈 곳은 자리비움이다.
type Block = (i64, i64, &'static [(u16, f64)]);
const PLAN: &[Block] = &[
    (
        9 * 60 + 8,
        9 * 60 + 58,
        &[(CHROME, 4.0), (SLACK, 3.0), (KAKAO, 1.0), (CODE, 2.0)],
    ),
    (
        10 * 60 + 2,
        11 * 60 + 47,
        &[(CODE, 6.0), (TERMINAL, 2.0), (CHROME, 2.0)],
    ),
    (
        13 * 60 + 4,
        14 * 60 + 22,
        &[(FIGMA, 6.0), (CHROME, 1.0), (SLACK, 1.0)],
    ),
    (
        14 * 60 + 40,
        17 * 60 + 12,
        &[(CODE, 5.0), (CHROME, 3.0), (TERMINAL, 1.5), (SPOTIFY, 0.3)],
    ),
    (
        17 * 60 + 30,
        18 * 60 + 6,
        &[(SLACK, 2.0), (KAKAO, 2.0), (CHROME, 2.0)],
    ),
    (
        21 * 60 + 15,
        22 * 60 + 31,
        &[(CHROME, 5.0), (SPOTIFY, 1.0), (KAKAO, 2.0)],
    ),
];

/// 같은 날짜는 항상 같은 그림이 되도록 직접 만든 난수를 쓴다 (SplitMix64).
struct Rng(u64);
impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
    fn normal(&mut self) -> f64 {
        (-2.0 * (1.0 - self.unit()).ln()).sqrt() * (TAU * self.unit()).cos()
    }
}

struct Hand {
    rec: Recorder,
    rng: Rng,
    midnight_ms: i64,
    t: i64,
    next_tick: i64,
    pos: (f64, f64),
}

impl Hand {
    fn now(&self) -> Stamp {
        Stamp {
            unix_ms: self.midnight_ms + self.t,
            utc_offset_min: 540,
        }
    }

    /// 시간을 보내면서 수집기처럼 20초마다 `tick`과 저장을 한다.
    fn wait(&mut self, ms: f64) -> Result<(), Box<dyn Error>> {
        let end = self.t + ms as i64;
        while self.next_tick <= end {
            self.t = self.next_tick;
            let now = self.now();
            self.rec.tick(now, Some(now.unix_ms));
            if self.rec.flush_due(now) {
                self.rec.flush()?;
            }
            self.next_tick += 20_000;
        }
        self.t = end;
        Ok(())
    }

    fn cursor(&self) -> (i32, i32) {
        (self.pos.0 as i32, self.pos.1 as i32)
    }

    /// 사람 손처럼 천천히 출발해 빨라졌다가 느려지며, 약간 휘어진 길로 간다.
    fn move_to(&mut self, to: (f64, f64)) -> Result<(), Box<dyn Error>> {
        let from = self.pos;
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let dist = dx.hypot(dy);
        let ms = (120.0 + 130.0 * (dist / 40.0 + 1.0).log2()) * self.rng.range(0.8, 1.5);
        let bend = self.rng.normal() * 0.13;
        let wobble = (
            self.rng.range(1.0, 3.0),
            self.rng.range(0.0, TAU),
            dist * 0.012,
        );
        let steps = (ms / 8.0).max(1.0) as i32;
        for i in 1..=steps {
            let u = f64::from(i) / f64::from(steps);
            let s = u * u * u * (10.0 - 15.0 * u + 6.0 * u * u);
            let side = bend * (s * (1.0 - s)) * 4.0
                + wobble.2 / dist.max(1.0) * (wobble.0 * TAU * s + wobble.1).sin() * (1.0 - s);
            self.pos = (
                (from.0 + dx * s - dy * side).clamp(0.0, 2559.0),
                (from.1 + dy * s + dx * side).clamp(0.0, 1439.0),
            );
            self.wait(8.0)?;
            let (x, y) = self.cursor();
            self.rec.mouse_move(self.now(), x, y);
        }
        Ok(())
    }

    fn act(&mut self, app: u16) -> Result<(), Box<dyn Error>> {
        let h = habit(app);
        let roll = self.rng.unit();
        if roll < h.typing {
            let keys = self.rng.range(5.0, 40.0) as i32;
            let pace = self.rng.range(105.0, 210.0);
            for _ in 0..keys {
                let zone = match self.rng.unit() {
                    u if u < 0.42 => Zone::LeftAlpha,
                    u if u < 0.76 => Zone::RightAlpha,
                    u if u < 0.90 => Zone::SpaceEnter,
                    u if u < 0.95 => Zone::Modifier,
                    _ => Zone::NavFunc,
                };
                self.rec.key(self.now(), zone);
                let gap = pace * self.rng.range(0.5, 1.6);
                self.wait(gap)?;
            }
            return self.wait(400.0);
        }
        let (sx, sy, spread) = h.spots[(self.rng.unit() * h.spots.len() as f64) as usize];
        let to = (
            on_screen(sx + self.rng.normal() * spread) * 2560.0,
            on_screen(sy + self.rng.normal() * spread) * 1440.0,
        );
        self.move_to(to)?;
        let (x, y) = self.cursor();
        if self.rng.unit() < h.scrolling {
            for _ in 0..self.rng.range(3.0, 16.0) as i32 {
                self.rec.scroll(self.now(), Scroll::Down, x, y);
                let gap = self.rng.range(60.0, 260.0);
                self.wait(gap)?;
            }
        } else if self.rng.unit() < 0.7 {
            let right = self.rng.unit() < 0.08;
            self.wait(90.0)?;
            self.rec.click(
                self.now(),
                if right { Button::Right } else { Button::Left },
                x,
                y,
            );
        }
        // 대부분 짧게 쉬고, 가끔 화면을 읽느라 오래 멈춘다.
        let rest = if self.rng.unit() < 0.12 {
            self.rng.range(5_000.0, 25_000.0)
        } else {
            self.rng.range(250.0, 3_000.0)
        };
        self.wait(rest)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [dir, date] = args.as_slice() else {
        return Err("사용법: mock <빈 데이터 폴더> <YYYY-MM-DD>".into());
    };
    let dir = Path::new(dir);
    if dir.join(date).exists() {
        return Err(format!("{date} 기록이 이미 있습니다. 빈 폴더를 지정하세요.").into());
    }
    let days = days_from_civil(date).ok_or("날짜는 YYYY-MM-DD로 쓰세요.")?;

    fs::create_dir_all(dir)?;
    let app = |id, exe: &str, name: &str, color: Option<&str>| App {
        id,
        exe_name: exe.into(),
        display_name: name.into(),
        color_hex: color.map(Into::into),
    };
    let apps = [
        app(CODE, "Code.exe", "Code", Some("#0078D4")),
        app(CHROME, "chrome.exe", "Chrome", Some("#EA4335")),
        app(
            TERMINAL,
            "WindowsTerminal.exe",
            "WindowsTerminal",
            Some("#4D4D4D"),
        ),
        app(FIGMA, "Figma.exe", "Figma", Some("#A259FF")),
        app(SLACK, "slack.exe", "slack", None),
        app(KAKAO, "KakaoTalk.exe", "KakaoTalk", Some("#FEE500")),
        app(SPOTIFY, "Spotify.exe", "Spotify", Some("#1ED760")),
    ];
    fs::write(dir.join("apps.json"), serde_json::to_vec_pretty(&apps)?)?;

    let midnight_ms = (days * 86_400 - 9 * 3600) * 1000;
    let start = PLAN[0].0 * 60_000;
    let first = Stamp {
        unix_ms: midnight_ms + start,
        utc_offset_min: 540,
    };
    let mut hand = Hand {
        rec: Recorder::new(dir.to_owned(), SCREEN, first),
        rng: Rng(days as u64),
        midnight_ms,
        t: start,
        next_tick: start,
        pos: (1280.0, 720.0),
    };
    for &(from, to, mix) in PLAN {
        hand.t = from * 60_000;
        hand.next_tick = hand.t;
        let now = hand.now();
        hand.rec.resume(now);
        let end = to * 60_000;
        let total: f64 = mix.iter().map(|m| m.1).sum();
        while hand.t < end {
            let mut pick = hand.rng.range(0.0, total);
            let app = mix
                .iter()
                .find(|m| {
                    pick -= m.1;
                    pick < 0.0
                })
                .unwrap_or(&mix[0])
                .0;
            let now = hand.now();
            hand.rec.focus(now, app);
            // 한 앱에 몇 초에서 몇 분까지 머문다.
            let stay = (hand.rng.range(1.5, 6.2).exp() * 1000.0) as i64;
            let until = end.min(hand.t + stay);
            while hand.t < until {
                hand.act(app)?;
            }
        }
        let now = hand.now();
        hand.rec.pause(now);
    }
    hand.rec.flush()?;
    println!("{}", dir.join(date).display());
    Ok(())
}

/// 화면 밖으로 나간 목표는 안쪽으로 접는다. 잘라 내면 가장자리에 일직선이 생긴다.
fn on_screen(v: f64) -> f64 {
    let v = v.abs();
    (if v > 1.0 { 2.0 - v } else { v }).clamp(0.0, 1.0)
}

/// Howard Hinnant, days_from_civil
fn days_from_civil(date: &str) -> Option<i64> {
    let mut parts = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    Some(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}

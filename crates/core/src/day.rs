//! 하루 기록을 읽어 뷰어가 쓸 통계와 이벤트 목록을 만든다.
//!
//! 여기서 시각은 모두 그날 0시(현지)부터의 ms다.

use crate::{
    apps::App,
    format::{APP_IDLE, APP_UNKNOWN, Kind, read_focus, read_slot},
    recorder::FOCUS_FILE,
};
use serde::Serialize;
use std::{collections::BTreeMap, fs, io, path::Path};

const HOUR_MS: u32 = 3_600_000;
/// 커서가 이만큼 멈춰 있었으면 다음 이동은 새 획으로 본다. 그 사이의 거리는 세지 않는다.
const STROKE_BREAK_MS: u32 = 1000;
/// 조준을 이만큼 쉬면 다음 움직임은 중심에서 새로 시작한다.
const AIM_REST_MS: u32 = 150;
/// 중심과 화면 끝의 중간까지 가는 데 필요한 마우스 이동량. 더 멀리 움직일수록 천천히 뻗어 끝에는 닿지 않는다.
/// 조준은 대부분 좌우로 움직이므로, 납작한 띠가 되지 않게 위아래를 더 크게 보여 준다.
const AIM_HALFWAY: (f64, f64) = (900.0, 180.0);
/// 키 집계 창(3초) 하나에 이만큼 치면 몰입해서 타이핑한 것으로 본다.
const BURST_KEYS: u32 = 15;

#[derive(Debug, Serialize)]
pub struct Day {
    pub date: String,
    pub active_ms: u32,
    pub distance_m: f64,
    pub keys: u32,
    /// 사용 시간이 긴 순서.
    pub apps: Vec<AppUse>,
    /// 기록이 있는 시간대만.
    pub hours: Vec<Hour>,
    /// 포인터와 화면 이벤트. 양이 많아 JSON 대신 `packed_events`로 넘긴다.
    #[serde(skip)]
    pub events: Vec<DayEvent>,
}

#[derive(Debug, Serialize)]
pub struct AppUse {
    pub id: u16,
    pub name: String,
    pub color_hex: Option<String>,
    pub ms: u32,
}

#[derive(Debug, Serialize)]
pub struct Hour {
    pub hour: u32,
    pub active_ms: u32,
    /// (시작, 끝, 앱 ID). 자리비움은 뺀다.
    pub focus: Vec<(u32, u32, u16)>,
    /// 분당 타수 60개.
    pub kpm: Vec<u32>,
    pub bursts: Vec<Burst>,
}

/// 몰입해서 타이핑한 순간과 그때의 커서 위치.
#[derive(Debug, Serialize)]
pub struct Burst {
    pub t_ms: u32,
    pub x: u16,
    pub y: u16,
    pub keys: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct DayEvent {
    pub t_ms: u32,
    pub x: u16,
    pub y: u16,
    pub app: u16,
    pub kind: Kind,
    pub meta: u8,
}

impl Day {
    /// 이벤트당 12바이트: t_ms u32, x u16, y u16, app u16, kind u8, meta u8 (리틀 엔디언)
    pub fn packed_events(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.events.len() * 12);
        for e in &self.events {
            out.extend(e.t_ms.to_le_bytes());
            for v in [e.x, e.y, e.app] {
                out.extend(v.to_le_bytes());
            }
            out.extend([e.kind as u8, e.meta]);
        }
        out
    }
}

/// `YYYY-MM-DD` 모양인지. 이 검사를 통과한 이름만 경로에 쓴다.
pub(crate) fn is_day_name(name: &str) -> bool {
    name.len() == 10
        && name.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

fn slot_hour(file_name: &str) -> Option<u32> {
    let hour = file_name.strip_prefix("slot_")?.strip_suffix(".bin")?;
    hour.parse().ok().filter(|h| *h < 24)
}

/// 입력 기록이 있는 날짜를 오래된 순서로 돌려준다.
pub fn list(data_dir: &Path) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(data_dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        r => r?,
    };
    let mut days = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if is_day_name(&name) && !slots(&entry.path())?.is_empty() {
            days.push(name);
        }
    }
    days.sort();
    Ok(days)
}

/// 시간 순서로 정렬한 (시, 파일 이름).
fn slots(day_dir: &Path) -> io::Result<Vec<(u32, String)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(day_dir)? {
        if let Ok(name) = entry?.file_name().into_string()
            && let Some(hour) = slot_hour(&name)
        {
            found.push((hour, name));
        }
    }
    found.sort();
    Ok(found)
}

pub fn load(data_dir: &Path, date: &str) -> io::Result<Day> {
    if !is_day_name(date) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "날짜 형식이 올바르지 않습니다",
        ));
    }
    let dir = data_dir.join(date);

    let mut raw = Vec::new();
    let mut midnight = None;
    for (hour, name) in slots(&dir)? {
        let slot = fs::read(dir.join(&name))
            .and_then(|b| read_slot(&b))
            .map_err(|e| io::Error::new(e.kind(), format!("{name}: {e}")))?;
        midnight.get_or_insert(slot.start_unix.saturating_sub(i64::from(hour * 3600)));
        raw.extend(slot.events);
    }
    let Some(midnight) = midnight else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "이 날의 기록이 없습니다",
        ));
    };
    // ponytail: 하루 중에 시간대가 바뀌면 첫 파일의 시간대를 하루 전체에 쓴다.
    let since_midnight = |unix_ms: i64| {
        unix_ms
            .saturating_sub(midnight.saturating_mul(1000))
            .clamp(0, i64::from(24 * HOUR_MS - 1)) as u32
    };
    // 시계가 뒤로 바뀐 적이 있으면 순서가 섞여 있다.
    raw.sort_by_key(|(t, _)| *t);

    let mut focus: Vec<(u32, u16)> = match fs::read(dir.join(FOCUS_FILE)) {
        Ok(b) => read_focus(&b)
            .iter()
            .map(|&(s, id)| (since_midnight(i64::from(s) * 1000), id))
            .collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    focus.sort_by_key(|(t, _)| *t);

    let mut hours = BTreeMap::new();
    let mut usage = BTreeMap::new();
    let last_event = raw.last().map_or(0, |(t, _)| since_midnight(*t));
    for (i, &(start, app)) in focus.iter().enumerate() {
        let end = focus.get(i + 1).map_or(last_event, |next| next.0);
        if app != APP_IDLE && end > start {
            *usage.entry(app).or_insert(0) += end - start;
            add_span(&mut hours, start, end, app);
        }
    }

    let (mut distance_m, mut keys) = (0.0, 0);
    let mut events = Vec::with_capacity(raw.len());
    let mut pen = Pen::default();
    let mut aim = Aim::default();
    let mut windows: Vec<Burst> = Vec::new();
    for (unix_ms, e) in raw {
        let t = since_midnight(unix_ms);
        let (mut x, mut y) = (e.x, e.y);
        let mut starts = false;
        match e.kind {
            Kind::KeyZone => {
                let n = u32::from(e.x);
                keys += n;
                // 창의 끝 시각이 정각이면 그 앞의 분에 친 것이다.
                let typed = t.saturating_sub(1);
                hour_of(&mut hours, typed).kpm[(typed % HOUR_MS / 60_000) as usize] += n;
                match windows.last_mut() {
                    Some(w) if w.t_ms == t => w.keys += n,
                    _ => {
                        let (x, y) = pen
                            .last
                            .map_or((u16::MAX / 2, u16::MAX / 2), |p| (p.1, p.2));
                        windows.push(Burst {
                            t_ms: t,
                            x,
                            y,
                            keys: n,
                        });
                    }
                }
                continue;
            }
            Kind::Screen => pen.set_screen(e.x, e.y, e.meta),
            Kind::Aim => {
                // 마우스가 움직인 양은 화면 거리가 아니므로 이동 거리에 넣지 않는다.
                pen.last = None;
                if e.meta == 1 {
                    aim = Aim::at(e.x, e.y);
                    continue;
                }
                starts = aim.turn(t, e.x as i16, e.y as i16);
                (x, y) = aim.position();
                hour_of(&mut hours, t);
            }
            // 숨은 커서의 클릭은 중심에 기록되어 있다. 조준이 멈춘 자리로 옮긴다.
            _ if aim.origin == (e.x, e.y) && aim.last.is_some() => {
                (x, y) = aim.position();
                hour_of(&mut hours, t);
            }
            _ => {
                aim.last = None;
                distance_m += pen.move_to(t, e.x, e.y);
                hour_of(&mut hours, t);
            }
        }
        let before = focus.partition_point(|(start, _)| *start <= t);
        let app = focus[..before]
            .iter()
            .rev()
            .map(|f| f.1)
            .find(|id| *id != APP_IDLE);
        let app = app.unwrap_or(APP_UNKNOWN);
        let event = DayEvent {
            t_ms: t,
            x,
            y,
            app,
            kind: e.kind,
            meta: e.meta,
        };
        if starts {
            let (x, y) = aim.origin;
            events.push(DayEvent {
                x,
                y,
                meta: 1,
                ..event
            });
        }
        events.push(event);
    }
    for w in windows {
        if w.keys >= BURST_KEYS {
            hour_of(&mut hours, w.t_ms.saturating_sub(1)).bursts.push(w);
        }
    }

    Ok(Day {
        date: date.to_owned(),
        active_ms: usage.values().sum(),
        distance_m,
        keys,
        apps: name_apps(data_dir, usage)?,
        hours: hours.into_values().collect(),
        events,
    })
}

fn hour_of(hours: &mut BTreeMap<u32, Hour>, t_ms: u32) -> &mut Hour {
    let hour = t_ms / HOUR_MS;
    hours.entry(hour).or_insert_with(|| Hour {
        hour,
        active_ms: 0,
        focus: Vec::new(),
        kpm: vec![0; 60],
        bursts: Vec::new(),
    })
}

fn add_span(hours: &mut BTreeMap<u32, Hour>, mut start: u32, end: u32, app: u16) {
    while start < end {
        let stop = end.min((start / HOUR_MS + 1) * HOUR_MS);
        let hour = hour_of(hours, start);
        hour.active_ms += stop - start;
        hour.focus.push((start, stop, app));
        start = stop;
    }
}

/// 언리얼 엔진이 실행 파일 이름에 붙이는 꼬리말을 뗀다. `VALORANT-Win64-Shipping` => `VALORANT`
fn short(name: &str) -> &str {
    ["-Win64-Shipping", "-WinGDK-Shipping"]
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name)
}

fn name_apps(data_dir: &Path, usage: BTreeMap<u16, u32>) -> io::Result<Vec<AppUse>> {
    let known: Vec<App> = match fs::read(data_dir.join("apps.json")) {
        Ok(b) => serde_json::from_slice(&b)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let mut apps: Vec<_> = usage
        .into_iter()
        .map(|(id, ms)| {
            let app = known.iter().find(|a| a.id == id);
            AppUse {
                id,
                name: app
                    .map_or("알 수 없는 앱", |a| short(&a.display_name))
                    .to_owned(),
                color_hex: app.and_then(|a| a.color_hex.clone()),
                ms,
            }
        })
        .collect();
    apps.sort_by_key(|a| std::cmp::Reverse(a.ms));
    Ok(apps)
}

/// 숨은 커서의 움직임을 중심에서 뻗어 나가는 궤적으로 바꾼다.
struct Aim {
    origin: (u16, u16),
    /// 이번 조준을 시작한 뒤로 마우스가 움직인 양.
    moved: (f64, f64),
    last: Option<u32>,
}

impl Default for Aim {
    fn default() -> Self {
        Aim::at(u16::MAX / 2, u16::MAX / 2)
    }
}

impl Aim {
    fn at(x: u16, y: u16) -> Self {
        Aim {
            origin: (x, y),
            moved: (0.0, 0.0),
            last: None,
        }
    }

    /// 새 조준이 시작되었으면 `true`.
    fn turn(&mut self, t: u32, dx: i16, dy: i16) -> bool {
        let starts = self.last.is_none_or(|last| t - last >= AIM_REST_MS);
        if starts {
            self.moved = (0.0, 0.0);
        }
        self.last = Some(t);
        self.moved.0 += f64::from(dx);
        self.moved.1 += f64::from(dy);
        starts
    }

    fn position(&self) -> (u16, u16) {
        let toward = |origin: u16, d: f64, halfway: f64| {
            // ponytail: 중심에서 가까운 쪽 끝까지를 모니터의 절반으로 본다. 세 대 중 가운데 모니터면 옆까지 뻗는다.
            let reach = f64::from(origin.min(u16::MAX - origin)) * 0.95;
            (f64::from(origin) + reach * d / (d.abs() + halfway)) as u16
        };
        (
            toward(self.origin.0, self.moved.0, AIM_HALFWAY.0),
            toward(self.origin.1, self.moved.1, AIM_HALFWAY.1),
        )
    }
}

/// 이어진 획을 따라가며 실제 이동 거리를 잰다.
#[derive(Default)]
struct Pen {
    last: Option<(u32, u16, u16)>,
    /// 정규화 좌표 1당 미터 (가로, 세로).
    scale: (f64, f64),
}

impl Pen {
    fn set_screen(&mut self, w: u16, h: u16, meta: u8) {
        let dpi = 96.0 * f64::from(meta.max(1)) * 5.0 / 100.0;
        let axis = |px: u16| f64::from(px.saturating_sub(1)) / 65535.0 / dpi * 0.0254;
        self.scale = (axis(w), axis(h));
    }

    fn move_to(&mut self, t: u32, x: u16, y: u16) -> f64 {
        let last = self.last.replace((t, x, y));
        let Some((t0, x0, y0)) = last.filter(|l| t - l.0 < STROKE_BREAK_MS) else {
            return 0.0;
        };
        debug_assert!(t >= t0);
        let dx = (f64::from(x) - f64::from(x0)) * self.scale.0;
        let dy = (f64::from(y) - f64::from(y0)) * self.scale.1;
        dx.hypot(dy)
    }
}

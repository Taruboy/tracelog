//! 다운샘플링, 키 집계, 자리비움 판정, 버퍼링과 파일 분할.
//!
//! 시각은 모두 호출하는 쪽이 넘긴다. 시계가 앞뒤로 바뀌어도 기록은 그 시각 그대로 남는다.

use crate::day::is_day_name;
use crate::format::{
    self, APP_IDLE, EVENT_LEN, Event, FOCUS_LEN, Kind, encode_focus, encode_header,
};
use std::{
    fs,
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const MOVE_MIN_MS: i64 = 16;
const MOVE_SLOW_MS: i64 = 40;
const MOVE_MIN_PX: i64 = 8;
const KEY_WINDOW_MS: i64 = 3000;
const IDLE_MS: i64 = 180_000;
/// 이보다 오래 아무 호출이 없으면 PC가 절전이었던 것으로 본다. `tick`은 이보다 자주 불러야 한다.
const SLEEP_GAP_MS: i64 = 60_000;
const FLUSH_AGE_MS: i64 = 120_000;
const FLUSH_BYTES: usize = 24 * 1024;
/// 디스크에 쓸 수 없을 때 메모리에 쌓아 둘 상한. 넘으면 새 입력을 버린다.
const MAX_PENDING_BYTES: usize = 256 * 1024;

const HOUR_MS: i64 = 3_600_000;
pub(crate) const FOCUS_FILE: &str = "focus_timeline.bin";

#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub unix_ms: i64,
    pub utc_offset_min: i16,
}

impl Stamp {
    fn local_ms(self) -> i64 {
        self.unix_ms + i64::from(self.utc_offset_min) * 60_000
    }
    fn local_hour(self) -> i64 {
        self.local_ms().div_euclid(HOUR_MS)
    }
    fn local_day(self) -> i64 {
        self.local_hour().div_euclid(24)
    }
    fn at(self, unix_ms: i64) -> Self {
        Stamp { unix_ms, ..self }
    }
    fn hour_start(self) -> i64 {
        self.unix_ms - self.local_ms().rem_euclid(HOUR_MS)
    }
    fn day_start(self) -> i64 {
        self.unix_ms - self.local_ms().rem_euclid(24 * HOUR_MS)
    }
}

/// 모든 모니터를 합친 가상 스크린. 주 모니터의 왼쪽이나 위에 모니터가 있으면 x, y가 음수다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: u16,
    pub h: u16,
    pub scale_pct: u16,
}

impl Screen {
    fn normalize(&self, px: i32, py: i32) -> (u16, u16) {
        let axis = |p: i32, origin: i32, len: u16| {
            let max = i64::from(len).max(2) - 1;
            ((i64::from(p) - i64::from(origin)).clamp(0, max) * 65535 / max) as u16
        };
        (axis(px, self.x, self.w), axis(py, self.y, self.h))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug)]
pub enum Scroll {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    LeftAlpha,
    RightAlpha,
    Modifier,
    SpaceEnter,
    NavFunc,
}

/// 이동을 기록할 때가 되었는지. 시계가 뒤로 바뀌었으면 바로 기록한다.
fn far_enough(dt: i64, dx: i64, dy: i64) -> bool {
    let dist2 = dx * dx + dy * dy;
    let fast = dt >= MOVE_MIN_MS && dist2 >= MOVE_MIN_PX * MOVE_MIN_PX;
    let slow = dt >= MOVE_SLOW_MS && dist2 > 0;
    dt < 0 || fast || slow
}

/// 아직 저장하지 않은, 한 시간 파일에 이어 붙일 이벤트 묶음.
struct Segment {
    hour: Stamp,
    last_ms: i64,
    bytes: Vec<u8>,
}

struct Focus {
    day: i64,
    record: [u8; FOCUS_LEN],
}

pub struct Recorder {
    dir: PathBuf,
    screen: Screen,
    last_seen: Stamp,

    segments: Vec<Segment>,
    focus: Vec<Focus>,
    /// 저장하지 않은 것 중 가장 오래된 기록의 시각.
    oldest_ms: Option<i64>,

    /// 마지막으로 기록한 커서 위치와 시각.
    last_move: Option<(i64, i32, i32)>,
    /// 마지막으로 기록한 조준의 중심. 커서가 보이거나 날이 바뀌면 다시 기록한다.
    aim_origin: Option<(i32, i32)>,

    /// 열려 있는 키 집계 창의 시작 시각과 구역별 타수. 순서는 어디에도 남지 않는다.
    keys_start: Option<Stamp>,
    keys: [u16; 5],

    app: Option<u16>,
    last_focus_ms: i64,
    /// 자리비움으로 판정한 시각.
    idle_at: Option<i64>,
}

impl Recorder {
    pub fn new(data_dir: PathBuf, screen: Screen, now: Stamp) -> Self {
        Recorder {
            dir: data_dir,
            screen,
            last_seen: now,
            segments: Vec::new(),
            focus: Vec::new(),
            oldest_ms: None,
            last_move: None,
            aim_origin: None,
            keys_start: None,
            keys: [0; 5],
            app: None,
            last_focus_ms: i64::MIN,
            idle_at: None,
        }
    }

    /// 커서 위치를 조회할 때가 되었는지. 고주사율 마우스의 이벤트 대부분을 여기서 거른다.
    pub fn move_due(&self, now: Stamp) -> bool {
        self.last_move
            .is_none_or(|(t, ..)| !(0..MOVE_MIN_MS).contains(&(now.unix_ms - t)))
    }

    pub fn mouse_move(&mut self, now: Stamp, px: i32, py: i32) {
        if let Some((t, x, y)) = self.last_move {
            let (dx, dy) = (i64::from(px) - i64::from(x), i64::from(py) - i64::from(y));
            if !far_enough(now.unix_ms - t, dx, dy) {
                return;
            }
        }
        self.aim_origin = None;
        self.pointer(now, Kind::Move, 0, px, py);
    }

    /// 커서가 숨어 있는 동안의 움직임. `dx`, `dy`는 지난번 `true`를 받은 뒤로 모은 양이고,
    /// (`px`, `py`)는 조준의 중심으로 볼 화면 위치다. 아직 기록할 만큼이 아니면 `false`.
    pub fn aim(&mut self, now: Stamp, dx: i32, dy: i32, px: i32, py: i32) -> bool {
        if let Some((t, ..)) = self.last_move
            && !far_enough(now.unix_ms - t, dx.into(), dy.into())
        {
            return false;
        }
        self.resume(now);
        self.last_move = Some((now.unix_ms, px, py));
        if self.aim_origin != Some((px, py)) {
            self.aim_origin = Some((px, py));
            let (x, y) = self.screen.normalize(px, py);
            self.emit(now, Kind::Aim, 1, x, y);
        }
        let delta = |d: i32| d.clamp(i16::MIN.into(), i16::MAX.into()) as i16 as u16;
        self.emit(now, Kind::Aim, 0, delta(dx), delta(dy));
        true
    }

    pub fn click(&mut self, now: Stamp, button: Button, px: i32, py: i32) {
        let kind = match button {
            Button::Left => Kind::LClick,
            Button::Right => Kind::RClick,
            Button::Middle => Kind::MClick,
        };
        self.pointer(now, kind, 0, px, py);
    }

    pub fn scroll(&mut self, now: Stamp, dir: Scroll, px: i32, py: i32) {
        self.pointer(now, Kind::Scroll, dir as u8, px, py);
    }

    fn pointer(&mut self, now: Stamp, kind: Kind, meta: u8, px: i32, py: i32) {
        self.resume(now);
        self.last_move = Some((now.unix_ms, px, py));
        let (x, y) = self.screen.normalize(px, py);
        self.emit(now, kind, meta, x, y);
    }

    pub fn key(&mut self, now: Stamp, zone: Zone) {
        self.resume(now);
        self.keys_start.get_or_insert(now);
        let n = &mut self.keys[zone as usize];
        *n = n.saturating_add(1);
    }

    pub fn set_screen(&mut self, now: Stamp, screen: Screen) {
        self.advance(now);
        if screen != self.screen {
            self.screen = screen;
            self.last_move = None;
            self.aim_origin = None;
            // 열린 묶음이 없으면 다음 묶음이 새 화면 정보로 시작한다.
            if !self.segments.is_empty() {
                self.emit_screen(now);
            }
        }
    }

    pub fn focus(&mut self, now: Stamp, app: u16) {
        self.advance(now);
        if self.app != Some(app) {
            self.app = Some(app);
            // 자리비움 중에 바뀐 앱은 돌아왔을 때 기록한다.
            if self.idle_at.is_none() {
                self.push_focus(now, app);
            }
        }
    }

    /// 주기적으로 부른다. `last_input_ms`는 OS가 아는 마지막 입력 시각이며, 잠금 중이면 `None`.
    pub fn tick(&mut self, now: Stamp, last_input_ms: Option<i64>) {
        self.advance(now);
        let Some(input) = last_input_ms else { return };
        match self.idle_at {
            // 1초는 두 시계의 해상도 차이에 대한 여유다.
            Some(t) if input > t + 1000 => self.wake(now),
            None if now.unix_ms - input >= IDLE_MS => self.go_idle(now, input),
            _ => {}
        }
    }

    /// 화면 꺼짐, 잠금, 절전, 종료: 지금부터 자리비움으로 본다.
    pub fn pause(&mut self, now: Stamp) {
        self.advance(now);
        self.close_keys(now);
        if self.idle_at.is_none() {
            self.go_idle(now, now.unix_ms);
        }
    }

    pub fn resume(&mut self, now: Stamp) {
        self.advance(now);
        self.wake(now);
    }

    fn wake(&mut self, now: Stamp) {
        if self.idle_at.take().is_some()
            && let Some(app) = self.app
        {
            self.push_focus(now, app);
        }
    }

    fn go_idle(&mut self, now: Stamp, since_ms: i64) {
        self.idle_at = Some(now.unix_ms);
        if self.app.is_some() {
            let t = since_ms.max(self.last_focus_ms).min(now.unix_ms);
            self.push_focus(now.at(t), APP_IDLE);
        }
    }

    /// 지난 호출 이후 지나간 경계(절전, 키 집계 창, 날짜)를 처리한다.
    fn advance(&mut self, now: Stamp) {
        let last = std::mem::replace(&mut self.last_seen, now);
        if self.idle_at.is_none() && now.unix_ms - last.unix_ms > SLEEP_GAP_MS {
            self.go_idle(last, last.unix_ms);
        }
        if let Some(start) = self.keys_start {
            let open = (0..KEY_WINDOW_MS).contains(&(now.unix_ms - start.unix_ms));
            if !open || start.local_hour() != now.local_hour() {
                self.close_keys(now);
            }
        }
        if now.local_day() != last.local_day() {
            self.aim_origin = None;
        }
        if now.local_day() != last.local_day()
            && self.idle_at.is_none()
            && let Some(app) = self.app
        {
            let forward = now.local_day() > last.local_day();
            let t = if forward {
                now.day_start()
            } else {
                now.unix_ms
            };
            self.push_focus(now.at(t), app);
        }
    }

    fn close_keys(&mut self, now: Stamp) {
        let Some(start) = self.keys_start.take() else {
            return;
        };
        let end = (start.unix_ms + KEY_WINDOW_MS).min(start.hour_start() + HOUR_MS - 1);
        let t = start.at(end.min(now.unix_ms));
        for (zone, n) in std::mem::take(&mut self.keys).into_iter().enumerate() {
            if n > 0 {
                self.emit(t, Kind::KeyZone, zone as u8, n, 0);
            }
        }
    }

    fn emit_screen(&mut self, t: Stamp) {
        let s = self.screen;
        self.emit(t, Kind::Screen, (s.scale_pct / 5).min(255) as u8, s.w, s.h);
    }

    fn emit(&mut self, t: Stamp, kind: Kind, meta: u8, x: u16, y: u16) {
        if self.pending_bytes() >= MAX_PENDING_BYTES {
            return;
        }
        let continues = self.segments.last().is_some_and(|s| {
            s.hour.local_hour() == t.local_hour() && s.hour.utc_offset_min == t.utc_offset_min
        });
        if !continues {
            // 묶음은 항상 절대 시각과 화면 정보로 시작해, 앞부분이 없어도 읽을 수 있다.
            let mut bytes = Vec::with_capacity(1024);
            bytes.extend(Event::sync(t.unix_ms).encode());
            self.segments.push(Segment {
                hour: t.at(t.hour_start()),
                last_ms: t.unix_ms,
                bytes,
            });
            self.oldest_ms.get_or_insert(t.unix_ms);
            if kind != Kind::Screen {
                self.emit_screen(t);
            }
        }
        let Some(seg) = self.segments.last_mut() else {
            return;
        };
        let dt_ms = u16::try_from(t.unix_ms - seg.last_ms).unwrap_or_else(|_| {
            seg.bytes.extend(Event::sync(t.unix_ms).encode());
            0
        });
        seg.last_ms = t.unix_ms;
        seg.bytes.extend(
            Event {
                dt_ms,
                kind,
                meta,
                x,
                y,
            }
            .encode(),
        );
    }

    fn push_focus(&mut self, t: Stamp, app: u16) {
        self.last_focus_ms = t.unix_ms;
        self.oldest_ms.get_or_insert(t.unix_ms);
        let record = encode_focus((t.unix_ms / 1000) as u32, app);
        self.focus.push(Focus {
            day: t.local_day(),
            record,
        });
    }

    pub fn pending_bytes(&self) -> usize {
        self.segments.iter().map(|s| s.bytes.len()).sum::<usize>() + self.focus.len() * FOCUS_LEN
    }

    pub fn flush_due(&self, now: Stamp) -> bool {
        self.pending_bytes() >= FLUSH_BYTES
            || self
                .oldest_ms
                .is_some_and(|t| !(0..FLUSH_AGE_MS).contains(&(now.unix_ms - t)))
    }

    /// 모아 둔 기록을 파일에 이어 쓴다. 실패한 부분은 남겨 두고 다음 호출에서 다시 시도한다.
    pub fn flush(&mut self) -> io::Result<()> {
        while let Some(f) = self.focus.first() {
            let day = f.day;
            let n = self.focus.iter().take_while(|f| f.day == day).count();
            let bytes: Vec<u8> = self.focus[..n].iter().flat_map(|f| f.record).collect();
            append(
                &self.dir.join(day_name(day)).join(FOCUS_FILE),
                &[],
                FOCUS_LEN,
                &bytes,
            )?;
            self.focus.drain(..n);
        }
        while let Some(s) = self.segments.first() {
            let name = format!("slot_{:02}.bin", s.hour.local_hour().rem_euclid(24));
            let path = self.dir.join(day_name(s.hour.local_day())).join(name);
            let header = encode_header(s.hour.unix_ms / 1000, s.hour.utc_offset_min);
            append(&path, &header, EVENT_LEN, &s.bytes)?;
            self.segments.remove(0);
        }
        self.oldest_ms = None;
        Ok(())
    }
}

/// 온전한 레코드 뒤에 이어 쓴다. 지난 실행에서 잘린 레코드는 버리고, 실패하면 원래 길이로 되돌린다.
fn append(path: &Path, header: &[u8], record_len: usize, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let len = f.metadata()?.len();
    let (head, rec) = (header.len() as u64, record_len as u64);
    let end = if len < head {
        0
    } else {
        len - (len - head) % rec
    };
    f.set_len(end)?;
    f.seek(SeekFrom::Start(end))?;
    let written = if end < head {
        f.write_all(&[header, bytes].concat())
    } else {
        f.write_all(bytes)
    };
    if written.is_err() {
        let _ = f.set_len(end);
    }
    written
}

/// 지난 실행이 비정상 종료되어 앱 사용 구간이 열려 있으면, 마지막으로 저장한 시각에 닫는다.
/// 기록을 시작하기 전에 한 번 부른다.
pub fn close_crashed_session(data_dir: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(data_dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        r => r?,
    };
    let latest = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| is_day_name(n))
        .max();
    let Some(day) = latest.map(|n| data_dir.join(n)) else {
        return Ok(());
    };

    let path = day.join(FOCUS_FILE);
    let bytes = match fs::read(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        r => r?,
    };
    let Some(&(last, app)) = format::read_focus(&bytes).last() else {
        return Ok(());
    };
    if app == APP_IDLE {
        return Ok(());
    }
    let mut end = last;
    for e in fs::read_dir(&day)? {
        let modified = e?.metadata()?.modified()?;
        let secs = modified
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as u32);
        end = end.max(secs);
    }
    append(&path, &[], FOCUS_LEN, &encode_focus(end, APP_IDLE))
}

/// 1970-01-01부터의 날짜 수를 `YYYY-MM-DD`로 바꾼다 (Howard Hinnant, civil_from_days).
fn day_name(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::day_name;

    #[test]
    fn day_names() {
        for (days, name) in [
            (0, "1970-01-01"),
            (11_016, "2000-02-29"),
            (20_818, "2026-12-31"),
            (20_819, "2027-01-01"),
        ] {
            assert_eq!(day_name(days), name);
        }
    }
}

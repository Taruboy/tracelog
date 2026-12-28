//! 바이너리 저장 형식. 모든 정수는 리틀 엔디언이다.
//!
//! `slot_HH.bin`: 16바이트 헤더 + 8바이트 이벤트의 나열
//!   헤더: "TLOG", version u8, 예약 u8, utc_offset_min i16, start_unix i64
//!   이벤트: dt_ms u16, kind u8, meta u8, x u16, y u16
//!
//! `focus_timeline.bin`: [unix_sec u32, app_id u16]의 나열

use std::io;

const MAGIC: &[u8; 4] = b"TLOG";
const VERSION: u8 = 1;
pub(crate) const HEADER_LEN: usize = 16;
pub(crate) const EVENT_LEN: usize = 8;
pub(crate) const FOCUS_LEN: usize = 6;

/// 자리비움을 뜻하는 앱 ID.
pub const APP_IDLE: u16 = 0;
/// 실행 파일 이름을 알 수 없는 앱.
pub const APP_UNKNOWN: u16 = 1;
/// `apps.json`에 등록되는 첫 앱 ID.
pub const APP_FIRST: u16 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Move = 0,
    LClick = 1,
    RClick = 2,
    /// meta: 0 위, 1 아래, 2 왼쪽, 3 오른쪽
    Scroll = 3,
    /// 3초 창 하나의 구역별 타수. meta: 구역, x: 타수. 시각은 창의 끝이다.
    KeyZone = 4,
    MClick = 5,
    /// 절대 시각. x | y << 16 = Unix ms의 하위 32비트
    Sync = 6,
    /// x, y: 가상 스크린의 픽셀 크기, meta: 배율(%) / 5
    Screen = 7,
    /// 커서가 숨어 있는 동안(게임의 조준)의 움직임.
    /// meta 0: x, y는 지난 기록 이후 마우스가 움직인 양(i16). meta 1: x, y는 기준점의 정규화 좌표
    Aim = 8,
}

impl Kind {
    fn from_u8(v: u8) -> Option<Self> {
        use Kind::*;
        [
            Move, LClick, RClick, Scroll, KeyZone, MClick, Sync, Screen, Aim,
        ]
        .get(v as usize)
        .copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub dt_ms: u16,
    pub kind: Kind,
    pub meta: u8,
    pub x: u16,
    pub y: u16,
}

impl Event {
    pub(crate) fn sync(unix_ms: i64) -> Self {
        let low = unix_ms as u32;
        Event {
            dt_ms: 0,
            kind: Kind::Sync,
            meta: 0,
            x: low as u16,
            y: (low >> 16) as u16,
        }
    }

    pub(crate) fn encode(self) -> [u8; EVENT_LEN] {
        let ([a, b], [e, f], [g, h]) = (
            self.dt_ms.to_le_bytes(),
            self.x.to_le_bytes(),
            self.y.to_le_bytes(),
        );
        [a, b, self.kind as u8, self.meta, e, f, g, h]
    }
}

pub(crate) fn encode_header(start_unix: i64, utc_offset_min: i16) -> [u8; HEADER_LEN] {
    let mut h = [0; HEADER_LEN];
    h[..4].copy_from_slice(MAGIC);
    h[4] = VERSION;
    h[6..8].copy_from_slice(&utc_offset_min.to_le_bytes());
    h[8..].copy_from_slice(&start_unix.to_le_bytes());
    h
}

#[derive(Debug)]
pub struct Slot {
    pub start_unix: i64,
    pub utc_offset_min: i16,
    /// (Unix ms, 이벤트). Sync는 시각 계산에만 쓰고 목록에서는 뺀다.
    pub events: Vec<(i64, Event)>,
}

/// 끝이 잘린 이벤트와 모르는 종류의 이벤트는 건너뛴다.
pub fn read_slot(bytes: &[u8]) -> io::Result<Slot> {
    let invalid = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m);
    let (h, body) = bytes
        .split_first_chunk::<HEADER_LEN>()
        .ok_or_else(|| invalid("헤더가 없습니다"))?;
    if &h[..4] != MAGIC {
        return Err(invalid("TraceLog 파일이 아닙니다"));
    }
    if h[4] != VERSION {
        return Err(invalid("지원하지 않는 형식 버전입니다"));
    }
    let start_unix = i64::from_le_bytes(h[8..].try_into().unwrap());
    let start_ms = start_unix
        .checked_mul(1000)
        .ok_or_else(|| invalid("시작 시각이 올바르지 않습니다"))?;

    let mut now = start_ms;
    let mut events = Vec::with_capacity(body.len() / EVENT_LEN);
    for &[a, b, kind, meta, e, f, g, i] in body.as_chunks::<EVENT_LEN>().0 {
        let dt_ms = u16::from_le_bytes([a, b]);
        now = now.saturating_add(dt_ms.into());
        let (x, y) = (u16::from_le_bytes([e, f]), u16::from_le_bytes([g, i]));
        match Kind::from_u8(kind) {
            Some(Kind::Sync) => {
                // 헤더의 시작 시각에서 가장 가까운(±24일) 값으로 상위 비트를 복원한다.
                let low = u32::from(x) | u32::from(y) << 16;
                now = start_ms.saturating_add((low.wrapping_sub(start_ms as u32) as i32).into());
            }
            Some(kind) => events.push((
                now,
                Event {
                    dt_ms,
                    kind,
                    meta,
                    x,
                    y,
                },
            )),
            None => {}
        }
    }
    Ok(Slot {
        start_unix,
        utc_offset_min: i16::from_le_bytes([h[6], h[7]]),
        events,
    })
}

pub(crate) fn encode_focus(unix_sec: u32, app: u16) -> [u8; FOCUS_LEN] {
    let ([a, b, c, d], [e, f]) = (unix_sec.to_le_bytes(), app.to_le_bytes());
    [a, b, c, d, e, f]
}

/// [(Unix 초, 앱 ID)]
pub fn read_focus(bytes: &[u8]) -> Vec<(u32, u16)> {
    let records = bytes.as_chunks::<FOCUS_LEN>().0;
    records
        .iter()
        .map(|&[a, b, c, d, e, f]| (u32::from_le_bytes([a, b, c, d]), u16::from_le_bytes([e, f])))
        .collect()
}

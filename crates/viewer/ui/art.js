// 이벤트를 그림으로 옮긴다. DOM은 건드리지 않는다.

import { HOUR } from "./format.js";

export const Kind = { Move: 0, LClick: 1, RClick: 2, Scroll: 3, MClick: 5, Screen: 7, Aim: 8 };

/** core::day::STROKE_BREAK_MS와 같다. 이만큼 멈추면 획을 끊는다. */
const STROKE_BREAK_MS = 1000;
/** 이보다 오래 머문 자리에는 원을 남긴다. */
const REST_MS = 4000;

/** Rust의 `packed_events`가 만든 12바이트 묶음을 복사 없이 읽는다. */
export class Events {
  constructor(buffer, offset) {
    this.length = Math.floor((buffer.byteLength - offset) / 12);
    this.u32 = new Uint32Array(buffer, offset, this.length * 3);
    this.u16 = new Uint16Array(buffer, offset, this.length * 6);
    this.u8 = new Uint8Array(buffer, offset, this.length * 12);
  }
  t(i) { return this.u32[i * 3]; }
  x(i) { return this.u16[i * 6 + 2]; }
  y(i) { return this.u16[i * 6 + 3]; }
  app(i) { return this.u16[i * 6 + 4]; }
  kind(i) { return this.u8[i * 12 + 10]; }
  meta(i) { return this.u8[i * 12 + 11]; }
  /** 시각이 t 이상인 첫 이벤트. */
  from(t) {
    let lo = 0, hi = this.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (this.t(mid) < t) lo = mid + 1; else hi = mid;
    }
    return lo;
  }
}

/** 같은 기록은 항상 같은 그림이 되도록 시각을 씨앗으로 쓴다 (mulberry32). */
function random(seed) {
  return () => {
    seed = (seed + 0x6D2B79F5) | 0;
    let z = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    z = (z + Math.imul(z ^ (z >>> 7), 61 | z)) ^ z;
    return ((z ^ (z >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * 여러 시간대를 겹쳐 그린다. 한 시간대를 그릴 때마다 멈추므로 프레임에 나눠 그릴 수 있다.
 * @param ctx   왼쪽 위가 (0, 0)인 2D 컨텍스트. 앱을 고르면 이미 그려진 것까지 흐려지므로 빈 캔버스여야 한다.
 * @param box   {w, h, pad}
 * @param unit  선 굵기와 마커 크기의 배율. 1이면 기획서의 픽셀 값 그대로다.
 * @param style color: (앱 ID) => 색, blend: 합성 방식, only: 강조할 앱 ID 또는 null
 */
export function* paintHours(ctx, events, hours, box, unit, { color, blend, only }) {
  const pass = function* (shows) {
    for (const hour of hours) {
      drawHour(ctx, events, hour, box, unit, color, blend, shows);
      yield;
    }
  };
  if (only === null) {
    yield* pass(() => true);
    return;
  }
  yield* pass((app) => app !== only);
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalCompositeOperation = "destination-in";
  ctx.globalAlpha = 0.1;
  ctx.fillRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  ctx.restore();
  yield* pass((app) => app === only);
}

function drawHour(ctx, events, hour, { w, h, pad }, unit, color, blend, shows) {
  ctx.save();
  ctx.lineJoin = "round";
  ctx.globalCompositeOperation = blend;

  // 가상 스크린의 비율을 지키며 가운데에 맞춘다.
  let sw = 1920, sh = 1080, scale, ox, oy;
  const fit = () => {
    scale = Math.min((w - pad * 2) / sw, (h - pad * 2) / sh);
    ox = (w - sw * scale) / 2;
    oy = (h - sh * scale) / 2;
  };
  fit();
  const px = (x) => ox + (x / 65535) * sw * scale;
  const py = (y) => oy + (y / 65535) * sh * scale;

  const i0 = events.from(hour.hour * HOUR), i1 = events.from((hour.hour + 1) * HOUR);
  const marks = [];
  let a = null, b = null; // 직전 두 점 {t, x, y}
  let hatch = 0, aiming = false;
  for (let i = i0; i < i1; i++) {
    const kind = events.kind(i);
    if (kind === Kind.Screen) {
      if (events.x(i) !== sw || events.y(i) !== sh) {
        sw = events.x(i);
        sh = events.y(i);
        fit();
        a = b = null;
      }
      continue;
    }
    const c = { t: events.t(i), x: px(events.x(i)), y: py(events.y(i)) };
    const app = events.app(i);
    const pause = b ? c.t - b.t : 0;
    if (pause >= REST_MS) marks.push({ rest: pause, x: b.x, y: b.y, app });
    if (pause >= STROKE_BREAK_MS) a = b = null;

    if (kind === Kind.Scroll) {
      // 같은 자리에서 이어지는 스크롤은 옆으로 늘어서 빗금이 된다.
      hatch = b && b.x === c.x && b.y === c.y ? hatch + 1 : 0;
      marks.push({ kind, x: c.x, y: c.y, app, n: hatch });
      b ??= c;
      b.t = c.t;
      continue;
    }
    // 조준은 중심에서 새 획으로 시작한다. 커서가 다시 보일 때도 조준하던 곳과 잇지 않는다.
    if (kind === Kind.Aim ? events.meta(i) === 1 : kind === Kind.Move && aiming) a = b = null;
    if (kind === Kind.Aim || kind === Kind.Move) aiming = kind === Kind.Aim;
    else marks.push({ kind, x: c.x, y: c.y, app, held: Math.min(pause / 1000, 1) });
    if (b && (b.x !== c.x || b.y !== c.y)) {
      if (shows(app)) {
        const speed = Math.hypot(c.x - b.x, c.y - b.y) / scale / Math.max(c.t - b.t, 1); // 화면 px/ms
        const slow = 1 / (1 + speed * 1.1);
        ctx.strokeStyle = color(app);
        ctx.lineWidth = (0.4 + 1.8 * slow * slow) * unit;
        // 조준은 모두 같은 곳에서 시작하므로 옅게 그려야 중심이 뭉개지지 않는다.
        ctx.globalAlpha = (0.15 + 0.6 * slow) * (kind === Kind.Aim ? 0.45 : 1);
        ctx.beginPath();
        ctx.moveTo(a ? (a.x + b.x) / 2 : b.x, a ? (a.y + b.y) / 2 : b.y);
        ctx.quadraticCurveTo(b.x, b.y, (b.x + c.x) / 2, (b.y + c.y) / 2);
        ctx.stroke();
      }
      a = b;
      b = c;
    } else {
      b ??= c;
      b.t = c.t;
    }
  }

  for (const burst of hour.bursts) {
    const app = hour.focus.findLast(([from]) => from < burst.t_ms)?.[2];
    if (shows(app)) stipple(ctx, burst, px(burst.x), py(burst.y), unit, color(app));
  }
  for (const m of marks) if (shows(m.app)) mark(ctx, m, unit, color(m.app));
  ctx.restore();
}

function circle(ctx, x, y, r) {
  ctx.beginPath();
  ctx.arc(x, y, r, 0, Math.PI * 2);
}

function mark(ctx, m, unit, color) {
  ctx.strokeStyle = ctx.fillStyle = color;
  if (m.rest) {
    ctx.globalAlpha = 0.45;
    ctx.lineWidth = 0.6 * unit;
    circle(ctx, m.x, m.y, Math.min(4 + Math.sqrt(m.rest / 1000) * 2.2, 26) * unit);
    ctx.stroke();
  } else if (m.kind === Kind.Scroll) {
    if (m.n >= 12) return;
    // 작은 타일에서도 틱이 서로 붙어 면으로 보이지 않게 간격의 하한을 둔다.
    ctx.globalAlpha = 0.55;
    ctx.lineWidth = 0.5 * unit;
    const x = m.x + 6 * unit + m.n * Math.max(3 * unit, 2.4);
    ctx.beginPath();
    ctx.moveTo(x, m.y - 3.5 * unit);
    ctx.lineTo(x, m.y + 3.5 * unit);
    ctx.stroke();
  } else if (m.kind === Kind.RClick) {
    ctx.globalAlpha = 0.9;
    ctx.lineWidth = unit;
    const r = 5 * unit;
    ctx.beginPath();
    ctx.moveTo(m.x - r, m.y); ctx.lineTo(m.x + r, m.y);
    ctx.moveTo(m.x, m.y - r); ctx.lineTo(m.x, m.y + r);
    ctx.stroke();
  } else {
    ctx.globalAlpha = 0.9;
    circle(ctx, m.x, m.y, 2 * unit);
    if (m.kind === Kind.MClick) { ctx.lineWidth = unit; ctx.stroke(); return; }
    ctx.fill();
    ctx.globalAlpha = 0.3;
    ctx.lineWidth = 0.75 * unit;
    circle(ctx, m.x, m.y, (6 + 4 * m.held) * unit);
    ctx.stroke();
  }
}

/** 몰입해서 타이핑한 자리: 타수만큼의 점과 희미한 등고선. */
function stipple(ctx, burst, x, y, unit, color) {
  const next = random(burst.t_ms);
  ctx.strokeStyle = ctx.fillStyle = color;
  ctx.globalAlpha = 0.5;
  for (let i = 0; i < burst.keys; i++) {
    const r = Math.sqrt(-2 * Math.log(1 - next())) * 17 * unit;
    const angle = next() * Math.PI * 2;
    circle(ctx, x + r * Math.cos(angle), y + r * Math.sin(angle), (0.45 + 0.45 * next()) * unit);
    ctx.fill();
  }
  ctx.globalAlpha = 0.07;
  ctx.lineWidth = 0.6 * unit;
  circle(ctx, x, y, (26 + burst.keys * 0.6) * unit);
  ctx.stroke();
}

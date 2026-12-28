// 하루 전체를 한 장에 겹친 포스터. 정해진 논리 크기로 배치하고, 실제 픽셀 수는 부르는 쪽이 정한다.

import { paintHours } from "./art.js";
import { HOUR, TOP_APPS, duration, totals, two, weekday } from "./format.js";

/** A3은 297x420mm를 96dpi로 옮긴 크기다. */
export const RATIOS = { "16:10": [1600, 1000], A3: [1123, 1587] };
/** PNG의 픽셀 수. A3은 300dpi다. */
export const PNG_SIZES = { "16:10": [4800, 3000], A3: [3508, 4961] };

/**
 * 한 시간대씩 나눠 그린다.
 * @param style paintHours의 style에 font, paper, ink, ink2, line을 더한 것
 */
export function* paintPoster(ctx, ratio, day, events, style) {
  const [w, h] = RATIOS[ratio];
  const portrait = h > w;
  const m = 60;
  const inner = w - m * 2;
  const artHeight = portrait ? 800 : 690;

  ctx.save();
  ctx.translate(m, m);
  yield* paintHours(ctx, events, day.hours, { w: inner, h: artHeight, pad: 0 }, portrait ? 0.6 : 0.8, style);
  ctx.restore();

  const text = (s, x, y, size, { weight = 400, color = style.ink, align = "left", spacing = 0 } = {}) => {
    ctx.font = `${weight} ${size}px ${style.font}`;
    ctx.letterSpacing = `${spacing}px`;
    ctx.fillStyle = color;
    ctx.textAlign = align;
    ctx.fillText(s, x, y);
    return ctx.measureText(s).width;
  };
  const stats = (x, y, gap) => totals(day).forEach(([label, value], i) => {
    text(label, x + i * gap, y, 13, { color: style.ink2 });
    text(value, x + i * gap, y + 40, 34, { spacing: -1 });
  });
  const legend = (x, y, width) => day.apps.slice(0, TOP_APPS).forEach((app, i) => {
    const left = x + (i % 2) * (width / 2 + 16);
    const top = y + Math.floor(i / 2) * 27;
    const right = left + width / 2 - 16;
    ctx.globalAlpha = style.only === null || style.only === app.id ? 1 : 0.35;
    ctx.fillStyle = style.color(app.id);
    ctx.beginPath();
    ctx.arc(left + 5, top - 5, 5, 0, Math.PI * 2);
    ctx.fill();
    const time = text(duration(app.ms), right, top, 14, { color: style.ink2, align: "right" });
    text(fitted(ctx, app.name, right - left - time - 30), left + 20, top, 14);
    ctx.globalAlpha = 1;
  });
  const [year, month, date] = day.date.split("-");

  if (portrait) {
    barcode(ctx, day, m, 912, inner, style, text);
    // 날짜가 판면 너비를 꽉 채운다. 고정폭 글꼴이라 크기는 너비에 비례한다.
    ctx.font = `700 100px ${style.font}`;
    ctx.letterSpacing = "0px";
    const size = (inner / ctx.measureText(`${month}.${date}`).width) * 100;
    text(`${month}.${date}`, m, 1300, size, { weight: 700 });
    text(`${year} ${weekday(day.date)}`, m, 1400, 20);
    text("TRACELOG", m, h - m, 20, { weight: 700 });
    stats(m + inner * 0.36, 1394, 215);
    legend(m + inner * 0.36, h - m - 54, inner * 0.64);
  } else {
    barcode(ctx, day, m, 778, inner, style, text);
    const width = text(`${month}.${date}`, m - 6, h - m, 132, { weight: 700, spacing: -6 });
    text(`${year} ${weekday(day.date)}`, m + width + 18, h - m, 20);
    text("TRACELOG", m + width + 18, h - m - 28, 20, { weight: 700 });
    stats(m + 520, h - m - 54, 165);
    legend(m + 990, h - m - 54, inner - 990);
  }

  ctx.globalCompositeOperation = "destination-over";
  ctx.fillStyle = style.paper;
  ctx.fillRect(0, 0, w, h);
}

/** 첫 기록부터 마지막 기록까지의 앱 전환. 자리를 비운 시간은 가는 선으로 남긴다. */
function barcode(ctx, day, x, y, width, style, text) {
  const from = day.hours[0].hour, to = day.hours.at(-1).hour + 1;
  const at = (ms) => x + ((ms / HOUR - from) / (to - from)) * width;
  ctx.fillStyle = style.line;
  ctx.fillRect(x, y + 7, width, 1);
  for (const hour of day.hours) {
    for (const [a, b, app] of hour.focus) {
      ctx.globalAlpha = style.only === null || style.only === app ? 1 : 0.1;
      ctx.fillStyle = style.color(app);
      ctx.fillRect(at(a), y, at(b) - at(a), 15);
    }
  }
  ctx.globalAlpha = 1;
  text(`${two(from)}:00`, x, y + 36, 13, { color: style.ink2 });
  text(`${two(to)}:00`, x + width, y + 36, 13, { color: style.ink2, align: "right" });
}

function fitted(ctx, s, width) {
  if (ctx.measureText(s).width <= width) return s;
  while (s && ctx.measureText(`${s}…`).width > width) s = s.slice(0, -1);
  return `${s}…`;
}

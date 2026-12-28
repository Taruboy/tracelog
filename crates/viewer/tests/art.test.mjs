// node --test crates/viewer/tests/
import assert from "node:assert/strict";
import test from "node:test";
import { Events, Kind, paintHours } from "../ui/art.js";

const HOUR = 3_600_000;

/** [시각, x, y, 앱, 종류, meta]를 Rust의 packed_events와 같은 바이트로 만든다. */
function pack(rows) {
  const view = new DataView(new ArrayBuffer(rows.length * 12));
  rows.forEach(([t, x, y, app, kind, meta = 0], i) => {
    view.setUint32(i * 12, t, true);
    [x, y, app].forEach((v, k) => view.setUint16(i * 12 + 4 + k * 2, v, true));
    view.setUint8(i * 12 + 10, kind);
    view.setUint8(i * 12 + 11, meta);
  });
  return new Events(view.buffer, 0);
}

/** 무엇을 어떤 색으로 그렸는지만 적는 2D 컨텍스트. */
function recorder() {
  const log = [];
  const ctx = { log, canvas: { width: 320, height: 180 } };
  for (const f of ["save", "restore", "beginPath", "moveTo", "lineTo", "quadraticCurveTo", "arc", "setTransform"]) ctx[f] = () => {};
  ctx.stroke = () => log.push(ctx.strokeStyle);
  ctx.fill = () => log.push(ctx.fillStyle);
  ctx.fillRect = () => log.push(`${ctx.globalCompositeOperation} ${ctx.globalAlpha}`);
  return ctx;
}

const events = pack([
  [100, 1000, 1000, 2, Kind.Move],
  [200, 9000, 1000, 2, Kind.Move],
  [300, 9000, 9000, 3, Kind.Move],
  [400, 9000, 9000, 3, Kind.LClick],
  [500, 1000, 9000, 2, Kind.Move],
]);
const hours = [{
  hour: 0,
  focus: [[0, 250, 2], [250, 450, 3], [450, HOUR, 2]],
  bursts: [{ t_ms: 420, x: 5, y: 5, keys: 2 }],
}];
const paint = (only) => {
  const ctx = recorder();
  for (const _ of paintHours(ctx, events, hours, { w: 320, h: 180, pad: 0 }, 1, { color: (id) => `app${id}`, blend: "multiply", only }));
  return ctx.log;
};

test("앱을 고르지 않으면 모두 그리고 흐리게 하지 않는다", () => {
  const log = paint(null);
  assert.deepEqual([...new Set(log)].sort(), ["app2", "app3"]);
});

test("앱을 고르면 나머지를 먼저 그려 0.1로 흐리고 고른 앱을 그 위에 그린다", () => {
  const log = paint(2);
  const fade = log.indexOf("destination-in 0.1");
  assert.ok(fade > 0);
  assert.deepEqual([...new Set(log.slice(0, fade))], ["app3"]);
  assert.deepEqual([...new Set(log.slice(fade + 1))], ["app2"]);
});

test("강조해도 획의 개수는 달라지지 않는다", () => {
  assert.equal(paint(3).length, paint(null).length + 1);
});

test("조준은 중심에서 새 획으로 시작하고, 커서가 다시 보여도 선으로 잇지 않는다", () => {
  const ctx = recorder();
  const starts = [];
  ctx.moveTo = (x, y) => starts.push([Math.round(x), Math.round(y)]);
  const path = pack([
    [0, 0, 0, 2, Kind.Move],
    [20, 32768, 32768, 2, Kind.Aim, 1],
    [20, 40000, 32768, 2, Kind.Aim],
    [300, 32768, 32768, 2, Kind.Aim, 1],
    [300, 32768, 20000, 2, Kind.Aim],
    [400, 65535, 65535, 2, Kind.Move],
  ]);
  for (const _ of paintHours(ctx, path, [{ hour: 0, focus: [], bursts: [] }], { w: 320, h: 180, pad: 0 }, 1,
    { color: () => "", blend: "multiply", only: null }));
  assert.deepEqual(starts, [[160, 90], [160, 90]]);
});

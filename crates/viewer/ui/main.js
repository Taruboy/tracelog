import { Events, paintHours } from "./art.js";
import { HOUR, TOP_APPS, clock, duration, totals, two, weekday } from "./format.js";
import { PNG_SIZES, RATIOS, paintPoster } from "./poster.js";

const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

/** 아이콘 색을 아직 모르는 앱에 쓰는 색. */
const FALLBACK = ["#257DE0", "#F47230", "#00B894", "#F2A600", "#EE7FAC", "#008A17", "#6A4CE2", "#EC4647"];
/** 앱 색을 배경에 맞춘다. 종이에서는 채도를 낮춘 잉크, 어두운 화면에서는 밝은 네온 톤. */
const THEMES = {
  paper: { blend: "multiply", tone: (hex) => `oklch(from ${hex} clamp(0.4, l, 0.68) min(c * 0.88, 0.17) h)` },
  obsidian: { blend: "screen", tone: (hex) => `oklch(from ${hex} clamp(0.7, l + 0.08, 0.86) min(c, 0.17) h)` },
};

let days = [];
let current = null; // {day, events, size}
let colors = new Map(); // 앱 ID => 지금 테마의 색
let theme = localStorage.getItem("theme") === "obsidian" ? "obsidian" : "paper";
let view = "grid";
let ratio = "16:10";
let only = null; // 강조한 앱 ID
let zoomed = null; // 크게 보고 있는 시간대

function element(tag, props = {}, ...children) {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
}
function svg(cls, viewBox, rects) {
  const ns = "http://www.w3.org/2000/svg";
  const s = document.createElementNS(ns, "svg");
  s.setAttribute("class", cls);
  s.setAttribute("viewBox", viewBox);
  s.setAttribute("preserveAspectRatio", "none");
  s.setAttribute("aria-hidden", "true");
  for (const attrs of rects) {
    const r = document.createElementNS(ns, "rect");
    for (const k in attrs) r.setAttribute(k, attrs[k]);
    s.append(r);
  }
  return s;
}

// ---- 날짜 ----

function showDate(date) {
  $("date").textContent = `${date.replaceAll("-", ".")} ${weekday(date)}`;
  $("date").dateTime = date;
  const i = days.indexOf(date);
  $("prev").disabled = i <= 0;
  $("next").disabled = i >= days.length - 1;
}

async function open(date) {
  showDate(date);
  let buffer;
  try {
    buffer = await invoke("load_day", { date });
  } catch (e) {
    if ($("date").dateTime === date) {
      current = null;
      render(`${date} 기록을 열지 못했습니다.\n${e}`);
    }
    return;
  }
  if ($("date").dateTime !== date) return; // 그 사이 다른 날로 넘어갔다
  const again = current?.day.date === date;
  if (again && current.size === buffer.byteLength) return; // 새 기록이 없다
  const jsonLength = new DataView(buffer).getUint32(0, true);
  const day = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, jsonLength)));
  if (!day.hours.length) {
    current = null;
    render(`${date}에는 활동 기록이 없습니다.`);
    return;
  }
  current = { day, events: new Events(buffer, 4 + jsonLength), size: buffer.byteLength };
  if (!day.apps.slice(0, TOP_APPS).some((a) => a.id === only)) only = null;
  render();
  if (!again) scrollTo(0, 0);
}

/** 창이 다시 앞으로 나오면 그 사이 쌓인 기록을 보여 준다. 마지막 날을 보고 있었다면 새 날로 따라간다. */
async function refresh() {
  if ($("zoom").open) return;
  const shown = $("date").dateTime;
  const following = shown === (days.at(-1) ?? "");
  days = await invoke("list_days");
  if (following && days.length) await open(days.at(-1));
  else if (shown) showDate(shown);
}

function step(by) {
  const next = days[days.indexOf($("date").dateTime) + by];
  if (next) open(next);
}

// ---- 화면 ----

/** 고른 상태(테마, 보기, 비율, 앱)와 기록에 맞춰 화면 전체를 다시 만든다. */
function render(message = "") {
  document.documentElement.dataset.theme = theme;
  $("theme").ariaLabel = $("theme").title = theme === "paper" ? "어두운 테마로 바꾸기" : "밝은 테마로 바꾸기";
  press("views", view);
  press("ratios", ratio);
  $("message").textContent = message;
  $("message").hidden = !message;
  $("strip").hidden = !current;
  $("grid").hidden = !current || view !== "grid";
  $("poster").hidden = !current || view !== "poster";
  if (!current) return;

  const { day } = current;
  colors = new Map(day.apps.map((a) =>
    [a.id, THEMES[theme].tone(a.color_hex ?? FALLBACK[(a.id + 6) % FALLBACK.length])]));
  $("totals").replaceChildren(...totals(day).map(([label, value]) =>
    element("div", {}, element("dt", { textContent: label }), element("dd", { textContent: value }))));
  renderApps();
  if (view === "grid") {
    $("grid").replaceChildren(...day.hours.map((h) => tile(h)));
    const canvases = [...$("grid").querySelectorAll("canvas")];
    paint(function* () { for (const c of canvases) { paintTile(c); yield; } });
  } else {
    paint(paintPosterView);
  }
}

const press = (group, value) => {
  for (const b of $(group).children) b.ariaPressed = String(b.value === value);
};

function renderApps() {
  const list = $("apps");
  const focused = document.activeElement?.closest("#apps button")?.value;
  list.replaceChildren(...current.day.apps.slice(0, TOP_APPS).map((a) => {
    const dot = element("i");
    dot.style.background = colors.get(a.id);
    const chip = element("button", {
      value: a.id,
      ariaPressed: String(a.id === only),
      onclick() { only = only === a.id ? null : a.id; render(); },
    }, dot, a.name, element("span", { textContent: duration(a.ms) }));
    return element("li", { className: only === null || only === a.id ? "" : "dim" }, chip);
  }));
  list.querySelector(`button[value="${focused}"]`)?.focus();
}

/** 그리는 일을 프레임에 나눠 창이 멈추지 않게 한다. 새로 시작하면 앞의 것은 버린다. */
let painting = 0;
function paint(work) {
  const turn = ++painting;
  const steps = work();
  const next = () => {
    if (turn === painting && !steps.next().done) requestAnimationFrame(next);
  };
  next();
}

/** 지금 고른 모습. 그리는 도중에 테마나 날짜를 바꿔도 이 그림에는 섞이지 않는다. */
function style() {
  const palette = colors;
  return { color: (id) => palette.get(id) ?? "#808080", blend: THEMES[theme].blend, only };
}

/** 화면의 상자 크기에 맞춘 캔버스를 준비하고 좌표계를 논리 크기로 맞춘다. */
function context(canvas, box, width = box.width, height = box.height) {
  canvas.width = Math.round(box.width * devicePixelRatio);
  canvas.height = Math.round(box.height * devicePixelRatio);
  // CPU로 그리게 한다. 짧은 획 수만 개를 겹쳐 합성하면 GPU 캔버스는 타일당 0.4~1.2초,
  // CPU 캔버스는 0.1초 안쪽이다.
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  ctx.scale(canvas.width / width, canvas.height / height);
  return ctx;
}

// ---- 시간대 ----

const title = (hour) => `${two(hour.hour)}:00-${two(hour.hour + 1)}:00`;
const spanLength = (ms) => (ms < 60_000 ? `${Math.round(ms / 1000)}s` : duration(ms));

function tile(hour) {
  const names = [...new Set(hour.focus.toSorted((a, b) => b[1] - b[0] - (a[1] - a[0])).map((s) => appName(s[2])))];
  const keys = hour.kpm.reduce((a, b) => a + b, 0);
  const art = element("button", {
    className: "art",
    ariaLabel: [`${title(hour)} 크게 보기`, `활성 ${duration(hour.active_ms)}`, `${keys}타`, ...names.slice(0, 3)].join(", "),
    onclick() { zoom(hour); },
  }, artCanvas(hour));
  return element("article", { className: "tile" },
    element("header", {}, element("time", { textContent: title(hour) }),
      element("span", { textContent: `${Math.round(hour.active_ms / 60_000)}m` })),
    art, charts(hour));
}

const appName = (id) => current.day.apps.find((a) => a.id === id)?.name;
const artCanvas = (hour) => Object.assign(element("canvas"), { hour });

function charts(hour) {
  const start = hour.hour * HOUR;
  const focus = svg("focus", `0 0 ${HOUR} 6`, [
    { class: "axis", x: 0, y: 2.5, width: HOUR, height: 1 },
    ...hour.focus.map(([a, b, id]) => ({
      x: a - start, width: b - a, height: 6,
      style: `fill:${colors.get(id)};opacity:${only === null || only === id ? 1 : 0.1}`,
    })),
  ]);
  tooltip(focus, (at) => {
    const t = start + at * HOUR;
    const span = hour.focus.find(([a, b]) => a <= t && t < b);
    return span && `${appName(span[2])}  ${clock(span[0])}-${clock(span[1])}  ${spanLength(span[1] - span[0])}`;
  });

  const maxKpm = Math.max(1, ...current.day.hours.flatMap((h) => h.kpm));
  const rhythm = svg("rhythm", "0 0 60 12", [
    { class: "axis", x: 0, y: 11.5, width: 60, height: 0.5 },
    ...hour.kpm.flatMap((n, i) => {
      const height = 2 + 10 * (n / maxKpm);
      return n ? [{ x: i + 0.28, y: 12 - height, width: 0.44, height }] : [];
    }),
  ]);
  tooltip(rhythm, (at) => {
    const minute = Math.min(59, Math.floor(at * 60));
    return `${two(hour.hour)}:${two(minute)}  ${hour.kpm[minute]}타`;
  });
  return element("div", { className: "charts" }, focus, rhythm);
}

function paintTile(canvas) {
  const box = canvas.getBoundingClientRect();
  const { width: w, height: h } = box;
  const ctx = context(canvas, box);
  for (const _ of paintHours(ctx, current.events, [canvas.hour], { w, h, pad: 12 }, Math.min(1, w / 760), style()));
}

// ---- 크게 보기 ----

function zoom(hour) {
  zoomed = hour;
  const { hours } = current.day;
  const i = hours.indexOf(hour);
  $("zoom-title").textContent = title(hour);
  $("zoom-active").textContent = duration(hour.active_ms);
  $("zoom-prev").disabled = i === 0;
  $("zoom-next").disabled = i === hours.length - 1;
  const canvas = artCanvas(hour);
  $("zoom-body").replaceChildren(canvas, charts(hour));
  if (!$("zoom").open) $("zoom").showModal();
  paintTile(canvas);
}

function stepZoom(by) {
  const next = current.day.hours[current.day.hours.indexOf(zoomed) + by];
  if (next) zoom(next);
}

// ---- 포스터 ----

function* paintPosterView() {
  const { day, events } = current;
  const shown = $("poster").querySelector("canvas");
  const [w, h] = RATIOS[ratio];
  shown.ariaBusy = "true";
  // 1초쯤 걸리므로 뒤에서 그린 뒤 한 번에 바꾼다. 그동안 앞의 그림은 옅게 남는다.
  const canvas = element("canvas");
  canvas.style.aspectRatio = `${w} / ${h}`;
  canvas.dataset.ratio = ratio;
  canvas.role = "img";
  canvas.ariaLabel = [`${day.date} 포스터`, ...totals(day).flat()].join(" ");
  shown.style.aspectRatio = canvas.style.aspectRatio;
  shown.dataset.ratio = ratio;
  const ctx = context(canvas, shown.getBoundingClientRect(), w, h);
  yield* paintPoster(ctx, ratio, day, events, posterStyle());
  shown.replaceWith(canvas);
}

function posterStyle() {
  const css = getComputedStyle(document.documentElement);
  const token = (name) => css.getPropertyValue(name).trim();
  return {
    ...style(),
    font: token("--mono"), paper: token("--paper"), ink: token("--ink"), ink2: token("--ink-2"), line: token("--line"),
  };
}

async function posterPng(size, ...poster) {
  const canvas = new OffscreenCanvas(...PNG_SIZES[size]);
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  ctx.scale(canvas.width / RATIOS[size][0], canvas.height / RATIOS[size][1]);
  // 한 시간대를 그릴 때마다 쉬어 창이 멈추지 않게 한다.
  for (const _ of paintPoster(ctx, size, ...poster)) await new Promise((next) => setTimeout(next));
  return canvas.convertToBlob({ type: "image/png" });
}

/** 지금 보이는 비율, 테마, 강조 그대로 저장한다. */
async function savePoster() {
  const { day, events } = current;
  const poster = [ratio, day, events, posterStyle()];
  const say = (text) => { $("save-state").textContent = text; };
  $("save").disabled = true;
  try {
    say("");
    const name = await invoke("pick_png", { name: `TraceLog ${day.date}${ratio === "A3" ? " A3" : ""}.png` });
    if (!name) return;
    say("저장하는 중");
    const png = await posterPng(...poster);
    await invoke("write_png", await png.arrayBuffer());
    say(`${name}에 저장했습니다.`);
  } catch (e) {
    say(`저장하지 못했습니다. ${e.message ?? e}`);
  } finally {
    $("save").disabled = false;
  }
}

// ---- 도움말 ----

function tooltip(target, text) {
  const tip = $("tip");
  target.addEventListener("pointermove", (e) => {
    const box = target.getBoundingClientRect();
    const content = text(Math.min(0.99999, Math.max(0, (e.clientX - box.left) / box.width)));
    tip.togglePopover(Boolean(content));
    if (!content) return;
    tip.textContent = content;
    const left = Math.min(e.clientX + 10, innerWidth - tip.offsetWidth - 8);
    tip.style.left = `${left}px`;
    tip.style.top = `${box.top - tip.offsetHeight - 6}px`;
  });
  target.addEventListener("pointerleave", () => tip.togglePopover(false));
}

// ---- 시작 ----

$("prev").addEventListener("click", () => step(-1));
$("next").addEventListener("click", () => step(1));
$("zoom-prev").addEventListener("click", () => stepZoom(-1));
$("zoom-next").addEventListener("click", () => stepZoom(1));
$("zoom").addEventListener("close", () => {
  $("tip").togglePopover(false);
  $("zoom-body").replaceChildren(); // 큰 캔버스를 바로 놓아준다
});
$("theme").addEventListener("click", () => {
  theme = theme === "paper" ? "obsidian" : "paper";
  localStorage.setItem("theme", theme);
  render($("message").textContent);
});
for (const b of $("views").children) b.addEventListener("click", () => { view = b.value; render($("message").textContent); });
$("save").addEventListener("click", savePoster);
for (const b of $("ratios").children) b.addEventListener("click", () => { ratio = b.value; render(); });
addEventListener("keydown", (e) => {
  const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
  if (by) $("zoom").open ? stepZoom(by) : step(by);
});
let resizing;
addEventListener("resize", () => {
  clearTimeout(resizing);
  resizing = setTimeout(() => {
    if (!current) return;
    render();
    if ($("zoom").open) zoom(zoomed);
  }, 150);
});

render();
// 캔버스는 글꼴을 기다리지 않으므로 포스터를 그리기 전에 모두 불러온다. 실패하면 대체 글꼴로 그린다.
await Promise.allSettled([...document.fonts].map((font) => font.load()));
try {
  days = await invoke("list_days");
  if (days.length) await open(days.at(-1));
  else render("아직 기록이 없습니다.\nTraceLog 수집기를 켜 두고 PC를 쓰면, 몇 분 뒤부터 이곳에 하루가 그려집니다.");
} catch (e) {
  render(`기록 폴더를 열지 못했습니다.\n${e}`);
}
addEventListener("focus", () => refresh().catch(console.error));

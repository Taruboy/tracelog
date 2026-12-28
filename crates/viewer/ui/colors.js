// 하루의 앱마다 서로 구별되는 색을 고른다.

import { TOP_APPS } from "./format.js";

/** 아이콘 색을 모르거나 다른 앱과 비슷할 때 쓰는 색. */
export const FALLBACK = ["#257DE0", "#F47230", "#00B894", "#F2A600", "#EE7FAC", "#008A17", "#6A4CE2", "#EC4647"];

/** 화면에서 이보다 가까운 두 색은 작은 점으로는 구별하기 어렵다. */
const TOO_CLOSE = 0.09;

/** 테마가 채도와 밝기를 맞춘 뒤에도 남는 차이를 재기 위한 OKLab의 a, b. */
function hue(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const v = parseInt(hex.slice(i, i + 2), 16) / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const p = [1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
  const chroma = Math.hypot(...p);
  const shown = Math.min(chroma, 0.17) / (chroma || 1);
  return p.map((v) => v * shown);
}

const distance = (a, b) => {
  const [p, q] = [hue(a), hue(b)];
  return Math.hypot(p[0] - q[0], p[1] - q[1]);
};

/**
 * @param apps 사용 시간이 긴 순서. 범례에 나오는 앱끼리만 색을 구별한다.
 * @returns 앱 ID => 테마를 입히기 전의 색
 */
export function appColors(apps) {
  const colors = new Map(apps.map((a) => [a.id, a.color_hex ?? FALLBACK[(a.id + 6) % FALLBACK.length]]));
  const used = [];
  const nearest = (color) => Math.min(Infinity, ...used.map((u) => distance(u, color)));
  const clashing = [];
  // 아이콘 색이 겹치지 않는 앱을 먼저 정해, 새로 고르는 색이 그 색을 피하게 한다.
  for (const a of apps.slice(0, TOP_APPS)) {
    if (a.color_hex && nearest(a.color_hex) >= TOO_CLOSE) used.push(a.color_hex);
    else clashing.push(a);
  }
  for (const a of clashing) {
    const color = FALLBACK.reduce((best, c) => (nearest(c) > nearest(best) ? c : best));
    colors.set(a.id, color);
    used.push(color);
  }
  return colors;
}

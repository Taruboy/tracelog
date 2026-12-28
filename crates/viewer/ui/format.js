export const HOUR = 3_600_000;
export const TOP_APPS = 6;

export const two = (n) => String(n).padStart(2, "0");
export const clock = (ms) => `${two(Math.floor(ms / HOUR))}:${two(Math.floor(ms / 60_000) % 60)}`;

export function duration(ms) {
  const min = Math.round(ms / 60_000);
  return min >= 60 ? `${two(Math.floor(min / 60))}h ${two(min % 60)}m` : `${min}m`;
}

/** 요약 줄과 포스터에 함께 쓰는 하루 수치. */
export const totals = (day) => [
  ["ACTIVE", duration(day.active_ms)],
  ["DISTANCE", `${day.distance_m.toFixed(1)}m`],
  ["KEYS", day.keys.toLocaleString("en-US")],
];

export function weekday(date) {
  const [y, m, d] = date.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d)).toLocaleDateString("en-US", { weekday: "short", timeZone: "UTC" }).toUpperCase();
}

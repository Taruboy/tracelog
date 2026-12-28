// node --test crates/viewer/tests/colors.test.mjs
import assert from "node:assert/strict";
import test from "node:test";
import { FALLBACK, appColors } from "../ui/colors.js";

const app = (id, color_hex) => ({ id, color_hex });

test("서로 다른 아이콘 색은 그대로 쓴다", () => {
  const colors = appColors([app(2, "#FAC31F"), app(3, "#0F90D8"), app(4, "#8961DB"), app(5, "#8C8C8C")]);
  assert.deepEqual([...colors.values()], ["#FAC31F", "#0F90D8", "#8961DB", "#8C8C8C"]);
});

test("많이 쓴 앱이 아이콘 색을 갖고, 비슷한 앱은 남과 겹치지 않는 색을 받는다", () => {
  // 2026-12-28 실제 기록: VALORANT, chrome, claude, explorer, tracelog-viewer
  const apps = [app(2, "#F94653"), app(3, "#FAC31F"), app(4, "#DB7452"), app(5, "#F6C236"), app(6, "#F25836")];
  const colors = appColors(apps);
  assert.equal(colors.get(2), "#F94653");
  assert.equal(colors.get(3), "#FAC31F");
  for (const id of [5, 6]) assert.ok(FALLBACK.includes(colors.get(id)), `${id}: ${colors.get(id)}`);
  assert.equal(new Set(colors.values()).size, 5);
});

test("색을 바꿀 때 덜 쓴 앱의 아이콘 색을 빼앗지 않는다", () => {
  const colors = appColors([app(2, "#FAC31F"), app(3, "#F6C236"), app(4, "#257DE0")]);
  assert.equal(colors.get(4), "#257DE0");
  assert.notEqual(colors.get(3), "#257DE0");
});

test("아이콘 색이 없거나 앱이 많아도 모두 색을 받는다", () => {
  const colors = appColors(Array.from({ length: 20 }, (_, i) => app(i + 2, null)));
  assert.equal(colors.size, 20);
  assert.equal(new Set([...colors.values()].slice(0, 6)).size, 6);
});

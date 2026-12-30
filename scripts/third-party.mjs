// 실행 파일에 들어가는 크레이트의 라이선스 원문을 THIRD_PARTY_NOTICES.txt로 모은다.
//   node scripts/third-party.mjs
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = dirname(import.meta.dirname);
const cargo = (...args) => execFileSync("cargo", args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
const target = "x86_64-pc-windows-msvc";
const used = new Set(cargo("tree", "--locked", "--target", target, "-e", "normal", "--prefix", "none", "-f", "{p}")
  .split("\n").map((line) => line.split(" ").slice(0, 2).join(" ").trim()).filter(Boolean));
const packages = JSON.parse(cargo("metadata", "--locked", "--format-version", "1", "--filter-platform", target)).packages
  .filter((p) => p.source && used.has(`${p.name} v${p.version}`))
  .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));

// 패키지에 라이선스 파일이 없는 크레이트. 같은 저장소의 파일이나 scripts/licenses의 원문을 쓴다.
const dirOf = (name) => dirname(packages.find((p) => p.name === name).manifest_path);
const here = join(import.meta.dirname, "licenses");
const elsewhere = {
  "alloc-stdlib": () => [join(dirOf("alloc-no-stdlib"), "LICENSE")],
  selectors: () => [join(dirOf("cssparser"), "LICENSE")],
  "webview2-com": () => [join(here, "webview2-com.txt")],
  "webview2-com-macros": () => [join(here, "webview2-com.txt")],
  "webview2-com-sys": () => [join(here, "webview2-com.txt"), join(here, "WebView2Loader.txt")],
};

const texts = new Map();
for (const p of packages) {
  const dir = dirname(p.manifest_path);
  let files = readdirSync(dir).filter((f) => /^(licen[cs]e|copying|notice|unlicense)/i.test(f)).map((f) => join(dir, f)).filter((f) => statSync(f).isFile());
  if (!files.length) files = elsewhere[p.name]?.() ?? [];
  if (!files.length) throw new Error(`${p.name} ${p.version}의 라이선스 원문을 찾지 못했습니다. scripts/licenses에 넣고 elsewhere에 적으세요.`);
  for (const f of files) {
    const text = readFileSync(f, "utf8").replace(/\r\n/g, "\n").trim();
    if (!texts.has(text)) texts.set(text, []);
    texts.get(text).push(`${p.name} ${p.version}`);
  }
}

const rule = "=".repeat(78);
const row = (p) => `- ${p.name} ${p.version}: ${p.license ?? "라이선스 파일 참고"} (${p.repository ?? `https://crates.io/crates/${p.name}`})`;
const out = [
  "TraceLog에 들어 있는 다른 프로젝트와 라이선스",
  "",
  "TraceLog는 MIT 라이선스입니다. 실행 파일에는 아래 프로젝트의 코드가 들어 있습니다.",
  "MPL-2.0인 프로젝트는 고치지 않고 썼으며, 원본 소스는 적힌 주소와 https://crates.io 에서 받을 수 있습니다.",
  "Rust 표준 라이브러리는 MIT 또는 Apache-2.0입니다 (https://github.com/rust-lang/rust).",
  "글꼴 JetBrains Mono와 Pretendard의 라이선스(SIL OFL 1.1)는 별도 파일로 함께 배포합니다.",
  "",
  ...packages.map(row),
  ...[...texts].flatMap(([text, names]) => ["", rule, names.join(", "), rule, "", text]),
  "",
].join("\n");
writeFileSync(join(root, "THIRD_PARTY_NOTICES.txt"), out);
console.log(`크레이트 ${packages.length}개, 라이선스 원문 ${texts.size}개`);

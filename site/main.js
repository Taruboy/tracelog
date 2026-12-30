// 영상은 화면에 들어오면 저절로 재생되고, 고정된 버튼 하나로 모두 멈추거나 재생한다.
const videos = [...document.querySelectorAll("video")];
const button = document.getElementById("playback");
const icon = (d) => `<svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="${d}"/></svg>`;
const PLAY = icon("M8 5v14l11-7z") + "영상 재생", PAUSE = icon("M7 5h4v14H7zM13 5h4v14h-4z") + "영상 멈춤";
const visible = new Set();
let playing = true;

function sync() {
  button.innerHTML = playing ? PAUSE : PLAY;
  for (const video of videos) {
    if (!playing || !visible.has(video)) video.pause();
    // 절전 모드처럼 브라우저가 자동 재생을 막으면 버튼을 "재생"으로 돌려 놓는다.
    else video.play().catch((e) => { if (e.name === "NotAllowedError" && playing) { playing = false; sync(); } });
  }
}

button.addEventListener("click", () => { playing = !playing; sync(); });
button.hidden = false;
const watcher = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries) isIntersecting ? visible.add(target) : visible.delete(target);
  sync();
}, { threshold: 0.25 });
for (const video of videos) watcher.observe(video);
// 가려진 동안 브라우저가 멈춘 영상은 페이지가 다시 보일 때 이어서 재생한다.
document.addEventListener("visibilitychange", () => { if (!document.hidden) sync(); });

for (const link of document.querySelectorAll("#menu a")) {
  link.addEventListener("click", () => document.getElementById("menu").hidePopover());
}

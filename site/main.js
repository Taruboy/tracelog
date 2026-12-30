// 화면에 들어온 영상만 되풀이한다. 움직임 줄이기를 켠 사람에게는 첫 장면만 보이고, 원하면 눌러서 볼 수 있다.
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const icon = (d) => `<svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="${d}"/></svg>`;
const PLAY = icon("M8 5v14l11-7z"), PAUSE = icon("M7 5h4v14H7zM13 5h4v14h-4z");

for (const film of document.querySelectorAll(".film")) {
  const video = film.querySelector("video"), button = film.querySelector("button");
  let wanted = !calm.matches, visible = false;
  const sync = () => {
    button.innerHTML = wanted ? PAUSE : PLAY;
    button.ariaLabel = wanted ? "영상 멈추기" : "영상 재생하기";
    if (wanted && visible) video.play().catch(() => {});
    else video.pause();
  };
  button.hidden = false;
  button.addEventListener("click", () => { wanted = !wanted; sync(); });
  calm.addEventListener("change", () => { wanted = !calm.matches; sync(); });
  new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; sync(); }, { threshold: 0.25 }).observe(video);
  sync();
}

for (const link of document.querySelectorAll("#menu a")) {
  link.addEventListener("click", () => document.getElementById("menu").hidePopover());
}

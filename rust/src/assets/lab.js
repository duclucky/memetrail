const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const running = new Set();
const observer = new IntersectionObserver(entries => {
  let stagger = 0;
  for (const entry of entries) {
    if (!entry.isIntersecting) continue;
    const card = entry.target;
    observer.unobserve(card);
    card.classList.add("is-in-view");
    if (reduced.matches || typeof card.animate !== "function") continue;
    const delay = stagger++ * 90;
    const animation = card.animate(
      [{opacity: 0, transform: "translateY(18px)"}, {opacity: 1, transform: "translateY(0)"}],
      {duration: 480, delay, easing: "cubic-bezier(.2,.7,.3,1)", fill: "backwards"}
    );
    track(animation);
    for (const path of card.querySelectorAll(".lab-draw")) {
      const length = path.getTotalLength();
      track(path.animate(
        [{strokeDasharray: String(length), strokeDashoffset: length}, {strokeDasharray: String(length), strokeDashoffset: 0}],
        {duration: 1100, delay: delay + 100, easing: "cubic-bezier(.2,.7,.3,1)"}
      ));
    }
  }
}, {threshold: 0.12});
function track(animation) {
  running.add(animation);
  animation.finished.then(() => running.delete(animation), () => running.delete(animation));
}
for (const card of document.querySelectorAll("[data-lab-reveal]")) observer.observe(card);
if (!reduced.matches) {
  for (const [i, word] of [...document.querySelectorAll("[data-lab-word]")].entries()) {
    track(word.animate(
      [{opacity: 0, transform: "translateY(16px)"}, {opacity: 1, transform: "translateY(0)"}],
      {duration: 480, delay: i * 90, easing: "cubic-bezier(.2,.7,.3,1)"}
    ));
  }
}
reduced.addEventListener("change", () => {
  if (reduced.matches) for (const animation of running) animation.cancel();
});
window.addEventListener("pagehide", () => {
  observer.disconnect();
  for (const animation of running) animation.cancel();
});

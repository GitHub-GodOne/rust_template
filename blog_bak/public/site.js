const intro = document.querySelector(".journey");
if (intro && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
  try {
    if (!sessionStorage.getItem("timefold-visited")) {
      sessionStorage.setItem("timefold-visited", "1");
      intro.hidden = false;
      const dismiss = () => {
        intro.hidden = true;
      };
      intro
        .querySelector("button")
        .addEventListener("click", dismiss, { once: true });
      setTimeout(dismiss, 850);
    }
  } catch {
    /* Reading works with browser storage disabled. */
  }
}
const clock = document.querySelector(".clock-face");
if (clock) {
  const hands = ["hour", "minute", "second"].map((k) =>
    clock.querySelector("." + k),
  );
  function tick() {
    const now = new Date(Date.now() + 8 * 3600_000);
    const s = now.getUTCSeconds(),
      m = now.getUTCMinutes() + s / 60,
      h = now.getUTCHours() + m / 60;
    [h * 30, m * 6, s * 6].forEach(
      (angle, i) =>
        (hands[i].style.transform = `translateX(-50%) rotate(${angle}deg)`),
    );
    clock.parentElement.parentElement.setAttribute(
      "aria-label",
      `上海时间 ${now.toISOString().slice(11, 16)}`,
    );
  }
  tick();
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches)
    setInterval(tick, 1000);
}
const progress = document.querySelector(".reading-progress");
if (progress) {
  function update() {
    const extent = document.documentElement.scrollHeight - innerHeight;
    progress.style.transform = `scaleX(${extent > 0 ? Math.min(1, scrollY / extent) : 1})`;
  }
  update();
  addEventListener("scroll", update, { passive: true });
  addEventListener("resize", update);
}

const share = document.querySelector(".share");
if (share && navigator.clipboard) {
  share.hidden = false;
  share.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(location.origin + location.pathname);
      share.textContent = "链接已复制";
    } catch {
      share.textContent = "可复制地址栏中的链接";
    }
  });
}
const cover = document.querySelector(".article-cover");
if (cover) {
  const hide = () => {
    cover.hidden = true;
  };
  cover.addEventListener("error", hide);
  if (cover.complete && !cover.naturalWidth) hide();
}

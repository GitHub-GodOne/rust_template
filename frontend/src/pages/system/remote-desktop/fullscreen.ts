// Keep ownership local to the visible workspace, including the CSS fallback.
type FullscreenDocument = Document & {
  webkitFullscreenElement?: Element | null;
  webkitExitFullscreen?: () => void;
};
type FullscreenElement = HTMLElement & {
  webkitRequestFullscreen?: () => void;
};

export function fullscreenController(
  element: FullscreenElement,
  onChange: (active: boolean) => void,
) {
  const doc: FullscreenDocument = element.ownerDocument;
  const current = () => doc.fullscreenElement ?? doc.webkitFullscreenElement;
  const request = element.requestFullscreen ?? element.webkitRequestFullscreen;
  const exit = doc.exitFullscreen ?? doc.webkitExitFullscreen;
  let mode: "idle" | "requesting" | "native" | "fallback" = "idle";
  let disposed = false;

  function sync() {
    if (disposed || mode === "idle" || mode === "fallback") return;
    mode = current() === element ? "native" : "idle";
    onChange(mode === "native");
  }
  function leave() {
    if (mode === "fallback") {
      mode = "idle";
      onChange(false);
    } else if (current() === element && exit) {
      // Escape may already have started the native exit.
      void Promise.resolve(exit.call(doc)).catch(sync);
    }
  }
  function fallback() {
    if (!disposed && !current() && mode === "requesting") {
      mode = "fallback";
      onChange(true);
    }
  }
  function toggle() {
    if (disposed || mode === "requesting") return;
    if (mode !== "idle") return leave();
    if (current()) return;
    mode = "requesting";
    if (!request || !exit) return fallback();
    try {
      // Must be called directly from the click or shortcut, before any await.
      const result = request.call(element);
      if (result) {
        void result.then(() => {
          if (disposed && current() === element) leave();
          else sync();
        }, fallback);
      }
    } catch {
      fallback();
    }
  }
  function handleEscape(event: KeyboardEvent) {
    if (
      event.key === "Escape" &&
      !event.defaultPrevented &&
      mode === "fallback"
    )
      leave();
  }
  doc.addEventListener("fullscreenchange", sync);
  doc.addEventListener("webkitfullscreenchange", sync);
  doc.addEventListener("webkitfullscreenerror", fallback);
  doc.addEventListener("keydown", handleEscape);
  return {
    toggle,
    dispose() {
      disposed = true;
      doc.removeEventListener("fullscreenchange", sync);
      doc.removeEventListener("webkitfullscreenchange", sync);
      doc.removeEventListener("webkitfullscreenerror", fallback);
      doc.removeEventListener("keydown", handleEscape);
      if (mode !== "idle" && current() === element) leave();
    },
  };
}

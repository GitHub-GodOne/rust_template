import { bindRemoteKeyboard } from "../vnc/remoteKeyboard";

export type Send = (input: Record<string, unknown>) => void;

export function normalizeAddress(input: string) {
  const text = input.trim();
  if (
    !text ||
    text.length > 8192 ||
    /^(javascript|data|file|chrome|edge|devtools|about|blob):/i.test(text) ||
    Array.from(text).some((c) => c.charCodeAt(0) < 32)
  )
    return null;
  try {
    const url = new URL(
      /^[a-z][\w+.-]*:/i.test(text) && !/^[^/:]+:\d+(?:[/?#]|$)/.test(text)
        ? text
        : `https://${text}`,
    );
    if (
      !["http:", "https:"].includes(url.protocol) ||
      !url.hostname ||
      url.username ||
      url.password
    )
      return null;
    return url.href.length <= 8192 ? url.href : null;
  } catch {
    return null;
  }
}

export function viewport(canvas: HTMLCanvasElement) {
  // Local zoom never renegotiates the remote viewport.
  const container = canvas.parentElement ?? canvas;
  const w = container.clientWidth;
  const h = container.clientHeight;
  if (!w || !h) return null;
  const scale = Math.min(1, 1920 / w, 1200 / h);
  return {
    type: "viewport",
    width: Math.max(320, Math.round(w * scale)),
    height: Math.max(200, Math.round(h * scale)),
  };
}

// Keep one pending image so slow devices never queue a backlog of old frames.
export function framePainter(canvas: HTMLCanvasElement) {
  const context = canvas.getContext("2d", { alpha: false });
  let queued: Blob | undefined;
  let painting = false;
  let disposed = false;
  async function paint() {
    painting = true;
    while (queued && !disposed) {
      const frame = queued;
      queued = undefined;
      const image = await createImageBitmap(frame).catch(() => null);
      if (!image) continue;
      if (!disposed) {
        if (canvas.width !== image.width || canvas.height !== image.height) {
          canvas.width = image.width;
          canvas.height = image.height;
        }
        context?.drawImage(image, 0, 0);
      }
      image.close();
    }
    painting = false;
  }
  return {
    show(frame: Blob) {
      if (disposed) return;
      queued = frame;
      if (!painting) void paint();
    },
    dispose() {
      disposed = true;
      queued = undefined;
      context?.clearRect(0, 0, canvas.width, canvas.height);
    },
  };
}

const modifiers = (event: KeyboardEvent | MouseEvent) =>
  Number(event.altKey) +
  2 * Number(event.ctrlKey) +
  4 * Number(event.metaKey) +
  8 * Number(event.shiftKey);
const special: Record<string, number> = {
  Backspace: 8,
  Tab: 9,
  Enter: 13,
  Escape: 27,
  Delete: 46,
};

export function bindViewer(
  canvas: HTMLCanvasElement,
  field: HTMLTextAreaElement,
  send: Send,
) {
  const abort = new AbortController();
  const { signal } = abort;
  const key = (code: string, down: boolean) =>
    send({
      type: "key",
      key: code,
      code,
      down,
      which: special[code],
      modifiers: 0,
    });
  const unbind = bindRemoteKeyboard(
    field,
    (text) => send({ type: "text", text }),
    ({ code }) => {
      key(code, true);
      key(code, false);
    },
  );
  const pressed = new Map<string, KeyboardEvent>();
  function dispatchKey(e: KeyboardEvent, down: boolean) {
    send({
      type: "key",
      key: e.key,
      code: e.code,
      down,
      which: e.keyCode,
      modifiers: modifiers(e),
    });
  }
  field.addEventListener(
    "keydown",
    (e) => {
      if (
        e.defaultPrevented ||
        e.isComposing ||
        e.keyCode === 229 ||
        special[e.key] ||
        e.key === "Dead"
      )
        return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") return;
      // Printable input is committed by the textarea, including IME composition.
      if (
        e.key.length === 1 &&
        ((!e.ctrlKey && !e.metaKey) || e.getModifierState("AltGraph"))
      )
        return;
      if (
        !/^(Arrow(Left|Right|Up|Down)|Home|End|PageUp|PageDown|Insert|Control|Shift|Alt|Meta|F[1-9]|F1[0-2])$/.test(
          e.key,
        ) &&
        e.key.length !== 1
      )
        return;
      if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
      e.preventDefault();
      pressed.set(e.code, e);
      dispatchKey(e, true);
    },
    { signal },
  );
  field.addEventListener(
    "keyup",
    (e) => {
      if (pressed.delete(e.code)) dispatchKey(e, false);
    },
    { signal },
  );
  field.addEventListener(
    "blur",
    () => {
      for (const event of pressed.values()) dispatchKey(event, false);
      pressed.clear();
    },
    { signal },
  );
  field.addEventListener(
    "paste",
    (e) => {
      e.preventDefault();
      const text = e.clipboardData?.getData("text/plain");
      if (!text) return;
      // Split by Unicode characters rather than UTF-16 offsets.
      const characters = Array.from(text);
      for (let i = 0; i < characters.length; i += 4096) {
        send({ type: "text", text: characters.slice(i, i + 4096).join("") });
      }
    },
    { signal },
  );
  let touch:
    | {
        id: number;
        startX: number;
        startY: number;
        x: number;
        y: number;
        drag: boolean;
      }
    | undefined;
  let lastTap = { time: 0, x: 0, y: 0 };
  let frame = 0;
  const point = (event: MouseEvent) =>
    framePoint(canvas, event.clientX, event.clientY);
  const pointer = (
    action: "down" | "up" | "move",
    e: PointerEvent,
    clicks: number,
  ) => {
    const mobile = e.pointerType === "touch";
    const button = mobile
      ? "left"
      : e.button === 1
        ? "middle"
        : e.button === 2
          ? "right"
          : e.button === 0
            ? "left"
            : "none";
    send({
      type: "pointer",
      action,
      ...point(e),
      button,
      buttons: mobile ? (action === "down" ? 1 : 0) : e.buttons,
      clicks,
      modifiers: modifiers(e),
    });
  };
  let count = 1;
  canvas.addEventListener(
    "pointerdown",
    (e) => {
      if (
        e.pointerType === "touch" &&
        (!e.isPrimary ||
          canvas.parentElement?.classList.contains("is-trackpad"))
      ) {
        touch = undefined;
        return;
      }
      if (!e.isPrimary) return;
      e.preventDefault();
      cancelAnimationFrame(frame);
      canvas.setPointerCapture(e.pointerId);
      const now = performance.now();
      count =
        now - lastTap.time < 380 &&
        Math.hypot(e.clientX - lastTap.x, e.clientY - lastTap.y) < 6
          ? 2
          : 1;
      lastTap = { time: now, x: e.clientX, y: e.clientY };
      if (e.pointerType === "touch") {
        touch = {
          id: e.pointerId,
          startX: e.clientX,
          startY: e.clientY,
          x: e.clientX,
          y: e.clientY,
          drag: false,
        };
      } else {
        field.focus({ preventScroll: true });
        pointer("down", e, count);
      }
    },
    { signal },
  );
  canvas.addEventListener(
    "pointermove",
    (e) => {
      if (!e.isPrimary) return;
      if (e.pointerType === "touch") {
        if (!touch || touch.id !== e.pointerId) return;
        if (
          !touch.drag &&
          Math.hypot(touch.startX - e.clientX, touch.startY - e.clientY) < 5
        )
          return;
        touch.drag = true;
        send({
          type: "wheel",
          ...point(e),
          dx: touch.x - e.clientX,
          dy: touch.y - e.clientY,
          modifiers: 0,
        });
        touch.x = e.clientX;
        touch.y = e.clientY;
      } else {
        cancelAnimationFrame(frame);
        frame = requestAnimationFrame(() => pointer("move", e, 0));
      }
    },
    { signal },
  );
  function release(e: PointerEvent) {
    if (!e.isPrimary) return;
    cancelAnimationFrame(frame);
    if (e.pointerType === "touch") {
      const tap = touch && !touch.drag && e.type === "pointerup";
      touch = undefined;
      if (!tap) return;
      pointer("down", e, count);
    }
    pointer("up", e, count);
  }
  canvas.addEventListener("pointerup", release, { signal });
  canvas.addEventListener("pointercancel", release, { signal });
  canvas.addEventListener("contextmenu", (e) => e.preventDefault(), { signal });
  canvas.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      const scale =
        e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? canvas.height : 1;
      send({
        type: "wheel",
        ...point(e),
        dx: e.deltaX * scale,
        dy: e.deltaY * scale,
        modifiers: modifiers(e),
      });
    },
    { signal, passive: false },
  );
  return () => {
    cancelAnimationFrame(frame);
    abort.abort();
    unbind();
  };
}

export function framePoint(
  canvas: HTMLCanvasElement,
  clientX: number,
  clientY: number,
) {
  const bounds = canvas.getBoundingClientRect();
  const scale = Math.min(
    bounds.width / canvas.width,
    bounds.height / canvas.height,
  );
  const left = bounds.left + (bounds.width - canvas.width * scale) / 2;
  const top = bounds.top + (bounds.height - canvas.height * scale) / 2;
  return {
    x: Math.max(0, Math.min(canvas.width - 1, (clientX - left) / scale)),
    y: Math.max(0, Math.min(canvas.height - 1, (clientY - top) / scale)),
  };
}

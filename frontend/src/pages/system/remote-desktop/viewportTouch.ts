import { centroid, type Point, spread } from "../vnc/vncInput";
import type { RemoteViewport } from "./remoteViewport";

/** Observe direct touches before the protocol translates them to remote input.
 * Trackpad gestures are handled upstream by useVncPointerModes. */
export function attachViewportTouch(
  container: HTMLElement,
  viewport: RemoteViewport,
  {
    enabled = () => true,
    panOneFinger = false,
  }: { enabled?: () => boolean; panOneFinger?: boolean } = {},
) {
  const points = (list: TouchList) =>
    Array.from(list, (touch) => ({ x: touch.clientX, y: touch.clientY }));
  let state:
    | { last: Point; distance: number; travel: number; multi: boolean }
    | undefined;
  let handled = false;
  const start = (event: TouchEvent) => {
    if (!enabled()) {
      state = undefined;
      handled = false;
      return;
    }
    const fingers = points(event.touches);
    if (!fingers.length) return;
    if (!state) handled = false;
    state = {
      last: centroid(fingers),
      distance: spread(fingers),
      travel: 0,
      multi: Boolean(state?.multi) || fingers.length > 1,
    };
  };
  const move = (event: TouchEvent) => {
    if (!enabled() || !state || !event.touches.length) return;
    const fingers = points(event.touches);
    const next = centroid(fingers);
    const dx = next.x - state.last.x,
      dy = next.y - state.last.y;
    if (fingers.length > 1) {
      const distance = spread(fingers);
      // Leave stationary two-finger taps and scrolling at fit size to the peer.
      const pinch =
        state.distance > 0 &&
        Math.abs(distance - state.distance) > (handled ? 0 : 3);
      if (!pinch && !handled && !(viewport.zoomed && Math.hypot(dx, dy) > 5))
        return;
      if (pinch)
        viewport.zoomAt(state.last.x, state.last.y, distance / state.distance);
      viewport.panBy(dx, dy);
      state.distance = distance;
      handled = true;
    } else if (panOneFinger && !state.multi) {
      state.travel += Math.hypot(dx, dy);
      if (state.travel > 8) viewport.panBy(dx, dy);
    }
    state.last = next;
  };
  const end = (event: TouchEvent) => {
    if (!state) return;
    const fingers = points(event.touches);
    if (!fingers.length) {
      state = undefined;
      return;
    }
    state.last = centroid(fingers);
    state.distance = spread(fingers);
  };
  const options = { capture: true, passive: true };
  container.addEventListener("touchstart", start, options);
  container.addEventListener("touchmove", move, options);
  container.addEventListener("touchend", end, options);
  container.addEventListener("touchcancel", end, options);
  return {
    handled: () => handled,
    detach() {
      container.removeEventListener("touchstart", start, true);
      container.removeEventListener("touchmove", move, true);
      container.removeEventListener("touchend", end, true);
      container.removeEventListener("touchcancel", end, true);
    },
  };
}

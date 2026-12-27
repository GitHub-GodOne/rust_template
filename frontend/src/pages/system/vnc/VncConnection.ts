import RFB, { type RfbGesture } from "@novnc/novnc";
import { RemoteViewport } from "../remote-desktop/remoteViewport";
import { attachViewportTouch } from "../remote-desktop/viewportTouch";
import type { RemoteResolution } from "./RemoteResolutionSelect";

type Size = { w: number; h: number };

/** noVNC 1.7 uses _screenSize for both remote resize requests and local scaling.
 * Supply the preset only while it negotiates a resize. noVNC keeps handling
 * server capabilities, acknowledgements, rate limiting and pointer scaling.
 */
export class VncConnection extends RFB {
  readonly viewport: RemoteViewport;
  private readonly touch: ReturnType<typeof attachViewportTouch>;

  constructor(...args: ConstructorParameters<typeof RFB>) {
    super(...args);
    this._screen.style.position = "relative";
    this._screen.style.overflow = "hidden";
    this._canvas.style.margin = "0";
    this._canvas.style.maxWidth = "none";
    this.viewport = new RemoteViewport(this._screen, {
      getElement: () => this._canvas,
      getWidth: () => this._display.width,
      getHeight: () => this._display.height,
      getScale: () => this._display.scale,
      scale: (value) => {
        this._display.scale = value;
      },
    });
    this.touch = attachViewportTouch(this._screen, this.viewport);
    this.addEventListener("disconnect", this.touch.detach, { once: true });
    this.scaleViewport = true;
  }

  // noVNC draws its touch cursor on document.body, outside our hidden tab.
  setViewerActive(active: boolean) {
    const canvas = this._cursor._canvas;
    canvas.style.opacity = active ? "" : "0";
    if (!active) {
      canvas.style.visibility = "hidden";
      this.blur();
    }
  }

  protected override _updateScale() {
    if (this.viewport) this.viewport.layout();
    else super._updateScale();
  }

  // noVNC recognizes direct-touch gestures on its canvas. Consume pinches
  // locally before its default Ctrl+wheel mapping reaches the remote app.
  protected override _handleGesture(event: RfbGesture) {
    const { type } = event.detail;
    if (
      type === "pinch" ||
      (this.touch.handled() && (type === "twodrag" || type === "twotap"))
    )
      return;
    super._handleGesture(event);
  }

  private fixedSize?: Size;
  private requestedSize?: Size;
  onDesktopSize?: (width: number, height: number) => void;

  setResolution(resolution: RemoteResolution) {
    const [w, h] = resolution.split("x").map(Number);
    this.fixedSize = resolution === "auto" ? undefined : { w, h };
    this.resizeSession = true;
  }

  protected override _requestRemoteResize() {
    const size = this.fixedSize ?? super._screenSize();
    // A hidden session tab has no viewport to negotiate.
    if (size.w < 1 || size.h < 1) return;
    this.requestedSize = size;
    try {
      super._requestRemoteResize();
    } finally {
      this.requestedSize = undefined;
    }
  }

  protected override _screenSize() {
    return this.requestedSize ?? super._screenSize();
  }

  protected override _resize(width: number, height: number) {
    super._resize(width, height);
    this.onDesktopSize?.(width, height);
  }
}

import RFB from "@novnc/novnc";
import type { RemoteResolution } from "./RemoteResolutionSelect";

type Size = { w: number; h: number };

/** noVNC 1.7 uses _screenSize for both remote resize requests and local scaling.
 * Supply the preset only while it negotiates a resize. noVNC keeps handling
 * server capabilities, acknowledgements, rate limiting and pointer scaling.
 */
export class VncConnection extends RFB {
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

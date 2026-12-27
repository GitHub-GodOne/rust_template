declare module "@novnc/novnc" {
  type Credentials = { username?: string; password?: string; target?: string };
  export type RfbGesture = CustomEvent<{ type: string }>;
  export default class RFB extends EventTarget {
    constructor(
      target: HTMLElement,
      url: string | WebSocket,
      options?: { credentials?: Credentials },
    );
    scaleViewport: boolean;
    resizeSession: boolean;
    protected readonly _screen: HTMLDivElement;
    protected readonly _canvas: HTMLCanvasElement;
    protected readonly _display: {
      width: number;
      height: number;
      scale: number;
    };
    protected _updateScale(): void;
    protected _handleGesture(event: RfbGesture): void;
    protected _requestRemoteResize(): void;
    protected _screenSize(): { w: number; h: number };
    protected _resize(width: number, height: number): void;
    protected readonly _cursor: { _canvas: HTMLCanvasElement };
    focusOnClick: boolean;
    showDotCursor: boolean;
    viewOnly: boolean;
    background: string;
    disconnect(): void;
    sendCredentials(credentials: Credentials): void;
    sendKey(keysym: number, code: string | null, down?: boolean): void;
    sendCtrlAltDel(): void;
    clipboardPasteFrom(text: string): void;
    focus(options?: FocusOptions): void;
    blur(): void;
  }
}

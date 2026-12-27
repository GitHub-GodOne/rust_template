import {
  AimOutlined,
  CompressOutlined,
  ControlOutlined,
  MinusOutlined,
  PlusOutlined,
} from "@ant-design/icons";
import { Button, Popover, Segmented, Switch } from "antd";
import {
  type RefObject,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { RemoteViewport } from "../remote-desktop/remoteViewport";
import { attachViewportTouch } from "../remote-desktop/viewportTouch";
import {
  NOVNC_SURFACE,
  type PointerSurface,
  useVncPointerModes,
} from "../vnc/useVncPointerModes";
import { storeFlag, storedFlag } from "../vnc/viewerPrefs";
import type { useBrowserSession } from "./useBrowserSession";
import { type Send, framePoint } from "./viewer";
import "../vnc/vnc.css";

function pointerSurface(
  canvas: RefObject<HTMLCanvasElement>,
  send: Send,
): PointerSurface {
  const pointer = (
    action: string,
    x: number,
    y: number,
    button: number,
    buttons: number,
  ) => {
    if (!canvas.current) return;
    send({
      type: "pointer",
      action,
      ...framePoint(canvas.current, x, y),
      button: button === 2 ? "right" : button === 0 ? "left" : "none",
      buttons,
      clicks: action === "move" ? 0 : 1,
      modifiers: 0,
    });
  };
  return {
    element: () => canvas.current,
    move: (_, x, y, buttons) => pointer("move", x, y, -1, buttons),
    press: (_, x, y, button) =>
      pointer("down", x, y, button, button === 2 ? 2 : 1),
    release: (_, x, y, button) => pointer("up", x, y, button, 0),
    click: (_, x, y, button) => {
      pointer("move", x, y, -1, 0);
      pointer("down", x, y, button, button === 2 ? 2 : 1);
      pointer("up", x, y, button, 0);
    },
    scroll: (_, x, y, dx, dy) => {
      if (canvas.current)
        send({
          type: "wheel",
          ...framePoint(canvas.current, x, y),
          dx,
          dy,
          modifiers: 0,
        });
    },
  };
}
const nativeSurface = {
  ...NOVNC_SURFACE,
  element: (stage: HTMLElement) =>
    stage.querySelector(".rb-graphical canvas") as HTMLElement | null,
};

export function useBrowserPointer(
  session: ReturnType<typeof useBrowserSession>,
  visible: boolean,
  root: RefObject<HTMLElement>,
) {
  const { nativeDisplay, graphicalPeer, canvas, keyboard, send } = session;
  const enabled = visible && session.phase === "connected";
  const stageRef = useRef<HTMLDivElement>(null);
  const cursorRef = useRef<HTMLSpanElement>(null);
  const viewport = useRef<RemoteViewport>();
  const pid = useAuthStore((s) => s.user?.pid);
  const trackKey = `browser:trackpad:${pid}`;
  const imeKey = `browser:keyboard:${pid}`;
  const [trackpad, setTrackpad] = useState(() =>
    storedFlag(trackKey, () => false),
  );
  const [automatic, setAutomatic] = useState(() =>
    storedFlag(imeKey, () => true),
  );
  const [open, setOpen] = useState(false);
  const surface = useMemo(
    () => (nativeDisplay ? nativeSurface : pointerSurface(canvas, send)),
    [nativeDisplay, canvas, send],
  );
  useLayoutEffect(() => {
    const stage = stageRef.current;
    const frame = canvas.current;
    if (!stage || !frame || !enabled) return;
    if (nativeDisplay) {
      const peer = graphicalPeer.current?.peer;
      if (!peer) return;
      peer.setViewerActive(true);
      viewport.current = peer.viewport;
      const observer = new ResizeObserver(() => peer.viewport.layout());
      observer.observe(stage);
      peer.viewport.layout();
      return () => {
        observer.disconnect();
        peer.setViewerActive(false);
        viewport.current = undefined;
      };
    }
    const view = new RemoteViewport(stage, {
      getElement: () => frame,
      getWidth: () => frame.width,
      getHeight: () => frame.height,
      getScale: () => Number.parseFloat(frame.style.width) / frame.width || 0,
      scale: (value) => {
        frame.style.width = `${frame.width * value}px`;
        frame.style.height = `${frame.height * value}px`;
      },
    });
    viewport.current = view;
    const layout = () => {
      frame.style.width = "";
      view.layout();
    };
    const observer = new ResizeObserver(layout);
    observer.observe(stage);
    const changes = new MutationObserver(layout);
    changes.observe(frame, {
      attributes: true,
      attributeFilter: ["width", "height"],
    });
    const direct = attachViewportTouch(stage, view, {
      enabled: () => !stage.classList.contains("is-trackpad"),
    });
    layout();
    return () => {
      direct.detach();
      observer.disconnect();
      changes.disconnect();
      viewport.current = undefined;
    };
  }, [enabled, nativeDisplay, graphicalPeer, canvas]);

  useLayoutEffect(() => {
    const host = root.current;
    const stage = stageRef.current;
    const field = keyboard.current;
    if (!host || !field || !stage || !enabled) return;
    // The remote display is pixels. A synchronous focus in the tap gesture
    // keeps mobile keyboards available, including on Safari.
    let tap: { x: number; y: number; time: number } | undefined;
    const start = (e: TouchEvent) => {
      tap =
        e.target instanceof Element &&
        stage.contains(e.target) &&
        !e.target.closest("button") &&
        (trackpad || e.target.tagName === "CANVAS") &&
        e.touches.length === 1
          ? {
              x: e.touches[0].clientX,
              y: e.touches[0].clientY,
              time: performance.now(),
            }
          : undefined;
      if (tap && graphicalPeer.current)
        graphicalPeer.current.peer.focusOnClick = false;
    };
    const move = (e: TouchEvent) => {
      if (
        tap &&
        (e.touches.length !== 1 ||
          Math.hypot(
            tap.x - e.touches[0].clientX,
            tap.y - e.touches[0].clientY,
          ) > 7)
      )
        tap = undefined;
    };
    const end = (e: TouchEvent) => {
      if (
        tap &&
        !e.touches.length &&
        performance.now() - tap.time < 450 &&
        (automatic || document.activeElement === field)
      )
        field.focus({ preventScroll: true });
      tap = undefined;
    };
    const retain = (e: MouseEvent) => {
      if (document.activeElement === field) e.preventDefault();
    };
    const options = { capture: true, passive: true };
    host.addEventListener("touchstart", start, options);
    host.addEventListener("touchmove", move, options);
    host.addEventListener("touchend", end, options);
    stage.addEventListener("mousedown", retain, true);
    const focus = () => setOpen(true);
    const blur = () => setOpen(false);
    field.addEventListener("focus", focus);
    field.addEventListener("blur", blur);
    return () => {
      host.removeEventListener("touchstart", start, true);
      host.removeEventListener("touchmove", move, true);
      host.removeEventListener("touchend", end, true);
      stage.removeEventListener("mousedown", retain, true);
      field.blur();
      field.removeEventListener("focus", focus);
      field.removeEventListener("blur", blur);
    };
  }, [enabled, keyboard, automatic, root, graphicalPeer, trackpad]);
  useVncPointerModes({
    stageRef,
    cursorRef,
    enabled,
    trackpad,
    surface,
    rightClickArmed: false,
    onRightClickUsed: () => {},
    onPinch: (x, y, factor, dx, dy) => {
      viewport.current?.zoomAt(x - dx, y - dy, factor);
      viewport.current?.panBy(dx, dy);
    },
    onCursorMove: (x, y) => viewport.current?.follow(x, y),
  });
  const zoom = (factor: number) => {
    const box = stageRef.current?.getBoundingClientRect();
    if (box)
      viewport.current?.zoomAt(
        box.x + box.width / 2,
        box.y + box.height / 2,
        factor,
      );
  };
  const panel = (
    <div className="rb-gestures">
      <Segmented
        block
        value={trackpad ? "pad" : "direct"}
        options={[
          { label: t("触摸"), value: "direct" },
          { label: t("触控板"), value: "pad" },
        ]}
        onChange={(v) => {
          setTrackpad(v === "pad");
          storeFlag(trackKey, v === "pad");
        }}
      />
      <div>
        <Button
          icon={<MinusOutlined />}
          aria-label={t("缩小")}
          onClick={() => zoom(0.8)}
        />
        <Button
          icon={<CompressOutlined />}
          onClick={() => viewport.current?.fit()}
        >
          {t("适应窗口")}
        </Button>
        <Button
          icon={<PlusOutlined />}
          aria-label={t("放大")}
          onClick={() => zoom(1.25)}
        />
      </div>
      <div>
        {t("轻点唤起键盘")}
        <Switch
          checked={automatic}
          onChange={(value) => {
            storeFlag(imeKey, value);
            setAutomatic(value);
          }}
        />
      </div>
    </div>
  );
  const controls = (
    <Popover
      trigger="click"
      content={panel}
      placement="bottom"
      getPopupContainer={(node) =>
        root.current ?? node.parentElement ?? document.body
      }
    >
      <Button
        type="text"
        aria-label={t("触控与缩放")}
        title={t("触控与缩放")}
        icon={trackpad ? <AimOutlined /> : <ControlOutlined />}
      />
    </Popover>
  );
  return {
    cursorRef,
    stageRef,
    trackpad,
    controls,
    open,
    toggleKeyboard: () => {
      if (document.activeElement === keyboard.current) keyboard.current?.blur();
      else keyboard.current?.focus({ preventScroll: true });
    },
  };
}

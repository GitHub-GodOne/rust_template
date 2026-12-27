import { useCallback, useEffect, useRef, useState } from "react";
import {
  type BrowserStatus,
  browserTicket,
  installBrowser,
  openBrowserSocket,
} from "../../../api/admin/remoteBrowser";
import { t } from "../../../i18n";
import { type Send, bindViewer, framePainter, viewport } from "./viewer";

type Phase = "idle" | "connecting" | "connected";
export type RemoteTab = { id: string; title: string; url: string };
type Status =
  | { type: "instance"; id: string }
  | { type: "tabs"; active: string; tabs: RemoteTab[] }
  | { type: "location"; url: string; back: boolean; forward: boolean }
  | { type: "ready" | "graphical" | "window" }
  | { type: "loading"; active: boolean }
  | { type: "notice" | "end"; code: string; reference?: string };

function describe(code: string) {
  switch (code) {
    case "invalid_url":
      return t("仅支持 HTTP 或 HTTPS 网址");
    case "navigation":
      return t("服务器无法打开该网页，请检查网址和服务器网络");
    case "file":
      return t("远程浏览器不支持选择服务器文件");
    case "dialog":
      return t("已取消网页弹出的对话框");
    case "replaced":
      return t("已在其他窗口接管此浏览器");
    case "tab_limit":
      return t("每个浏览器最多打开 16 个标签页");
    case "idle":
      return t("长时间未操作，已断开连接");
    case "revoked":
      return t("连接已被关闭或登录已失效");
    case "native_window":
      return t(
        "无法采集浏览器窗口，请检查桌面登录状态、最小化状态及录屏和辅助功能权限",
      );
    case "display":
      return t("虚拟屏幕启动失败，请检查 Xvfb、x11vnc 和 xdotool");
    case "launch":
      return t("无法启动浏览器，请检查可执行文件和临时目录权限");
    case "exited":
      return t("浏览器在启动时退出，请用会话编号查询操作日志");
    case "startup_timeout":
      return t("等待浏览器就绪超时，请稍后重试");
    case "handshake":
      return t("无法连接浏览器调试服务，请检查浏览器版本和本机连接");
    case "stream":
      return t("浏览器画面传输中断，请重新连接");
    case "failed":
      return t("浏览器启动失败或意外退出，请检查服务器的浏览器与沙箱环境");
    default:
      return t("远程浏览器已断开，请检查是否已有连接，或稍后重试");
  }
}

export function useBrowserSession(visible: boolean, canConnect: boolean) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const keyboard = useRef<HTMLTextAreaElement>(null);
  const display = useRef<HTMLDivElement>(null);
  const graphicalPeer =
    useRef<ReturnType<typeof import("./graphical").attachDisplay>>();
  const [windowDisplay, setWindowDisplay] = useState(false);
  const [nativeDisplay, setNativeDisplay] = useState(false);
  const socket = useRef<WebSocket>();
  const painter = useRef<ReturnType<typeof framePainter>>();
  const generation = useRef(0);
  const [phase, setPhase] = useState<Phase>("idle");
  const [loading, setLoading] = useState(false);
  const [notice, setNotice] = useState("");
  const [tabs, setTabs] = useState<RemoteTab[]>([]);
  const [instance, setInstance] = useState<string>();
  const [activeTab, setActiveTab] = useState("");
  const currentTab = useRef("");
  const [address, setAddress] = useState("");
  const [history, setHistory] = useState({ back: false, forward: false });
  const [secure, setSecure] = useState(false);
  const url = useRef("");
  const editing = useRef(false);
  const timer = useRef<number>();

  const send = useCallback<Send>((input) => {
    const ws = socket.current;
    if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(input));
  }, []);
  const reset = useCallback(() => {
    generation.current++;
    window.clearTimeout(timer.current);
    const ws = socket.current;
    socket.current = undefined;
    graphicalPeer.current?.release();
    graphicalPeer.current = undefined;
    setNativeDisplay(false);
    setWindowDisplay(false);
    ws?.close();
    painter.current?.dispose();
    painter.current = undefined;
    keyboard.current?.blur();
    currentTab.current = "";
    setActiveTab("");
    setInstance(undefined);
    setTabs([]);
  }, []);
  const disconnect = useCallback(
    (reason = "") => {
      reset();
      setLoading(false);
      setPhase("idle");
      setNotice(reason);
      setHistory({ back: false, forward: false });
      setSecure(false);
      setAddress("");
      url.current = "";
      editing.current = false;
    },
    [reset],
  );

  useEffect(() => {
    const close = () => disconnect();
    window.addEventListener("remote-browser:close", close);
    window.addEventListener("pagehide", close);
    return () => {
      window.removeEventListener("remote-browser:close", close);
      window.removeEventListener("pagehide", close);
      reset();
    };
  }, [reset, disconnect]);

  useEffect(() => {
    if (!canConnect) disconnect();
  }, [canConnect, disconnect]);

  useEffect(() => {
    const display = canvas.current;
    const field = keyboard.current;
    if (phase !== "connected" || nativeDisplay || !field || !display) return;
    const detach = bindViewer(display, field, send);
    let timer: number;
    const resize = () => {
      const size = viewport(display);
      if (size) send(size);
    };
    const update = () => {
      if (!visible || document.hidden) {
        field.blur();
        send({ type: "pause" });
      } else {
        resize();
        send({ type: "resume" });
      }
    };
    const observer = new ResizeObserver(() => {
      window.clearTimeout(timer);
      timer = window.setTimeout(resize, 120);
    });
    observer.observe(display.parentElement ?? display);
    document.addEventListener("visibilitychange", update);
    update();
    return () => {
      detach();
      observer.disconnect();
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", update);
    };
  }, [phase, visible, send, nativeDisplay]);

  const connect = useCallback(
    async (
      target: string,
      refreshInstall?: () => Promise<BrowserStatus>,
      instanceId?: string,
      startEmpty = false,
    ) => {
      if (!canConnect) return;
      reset();
      setNotice("");
      editing.current = false;
      setAddress(target);
      url.current = target;
      setSecure(false);
      const current = ++generation.current;
      setPhase("connecting");
      try {
        if (refreshInstall) {
          await installBrowser();
          if (current !== generation.current) return;
          let status = await refreshInstall();
          while (status.installing && current === generation.current) {
            await new Promise((resolve) => window.setTimeout(resolve, 2000));
            if (current !== generation.current) return;
            status = await refreshInstall();
          }
          if (current !== generation.current) return;
          if (
            !status.available ||
            status.install_error ||
            (!target && !startEmpty)
          ) {
            setPhase("idle");
            return;
          }
        }
        const result = await browserTicket(instanceId);
        if (generation.current !== current || !canvas.current) return;
        const ws = openBrowserSocket(result.ticket);
        socket.current = ws;
        painter.current = framePainter(canvas.current);
        timer.current = window.setTimeout(
          () => disconnect(describe("startup_timeout")),
          42000,
        );
        ws.onclose = () => {
          if (socket.current === ws) disconnect(describe("closed"));
        };
        const handleControl = (event: MessageEvent) => {
          if (socket.current !== ws) return;
          if (event.data instanceof Blob) {
            painter.current?.show(event.data);
            return;
          }
          const msg = JSON.parse(event.data) as Status;
          switch (msg.type) {
            case "graphical": {
              setNativeDisplay(true);
              painter.current?.dispose();
              painter.current = undefined;
              // noVNC consumes binary frames. End notices remain JSON.
              ws.addEventListener(
                "message",
                (frame) => {
                  if (typeof frame.data === "string") {
                    frame.stopImmediatePropagation();
                    handleControl(frame);
                  }
                },
                { capture: true },
              );
              void import("./graphical")
                .then(({ attachDisplay }) => {
                  if (
                    socket.current !== ws ||
                    !display.current ||
                    !keyboard.current
                  )
                    return;
                  graphicalPeer.current = attachDisplay(
                    display.current,
                    keyboard.current,
                    ws,
                    target,
                    () => {
                      if (socket.current !== ws) return;
                      window.clearTimeout(timer.current);
                      setPhase("connected");
                    },
                    () => {
                      if (socket.current === ws) disconnect(describe("closed"));
                    },
                  );
                })
                .catch(() => {
                  if (socket.current === ws) disconnect(describe("display"));
                });
              break;
            }
            case "instance":
              setInstance(msg.id);
              break;
            case "tabs": {
              setTabs(msg.tabs);
              if (currentTab.current !== msg.active) {
                currentTab.current = msg.active;
                setActiveTab(msg.active);
                const active = msg.tabs.find((tab) => tab.id === msg.active);
                const value = active?.url ?? "";
                url.current = value;
                editing.current = false;
                setAddress(value);
                setSecure(value.startsWith("https://"));
                setHistory({ back: false, forward: false });
                setLoading(false);
                painter.current?.dispose();
                if (canvas.current)
                  painter.current = framePainter(canvas.current);
              }
              break;
            }
            case "window":
            case "ready": {
              setWindowDisplay(msg.type === "window");
              window.clearTimeout(timer.current);
              setPhase("connected");
              const size = canvas.current && viewport(canvas.current);
              if (size) send(size);
              if (target) send({ type: "navigate", url: target });
              break;
            }
            case "location":
              url.current = msg.url;
              setSecure(msg.url.startsWith("https://"));
              if (!editing.current) setAddress(msg.url);
              setHistory({ back: msg.back, forward: msg.forward });
              break;
            case "loading":
              setLoading(msg.active);
              break;
            case "notice":
              setNotice(describe(msg.code));
              break;
            case "end":
              disconnect(
                describe(msg.code) +
                  (msg.reference ? ` · ${msg.reference}` : ""),
              );
              break;
          }
        };
        ws.onmessage = handleControl;
      } catch {
        // The API client handles authorization and password confirmation errors.
        if (current === generation.current) {
          reset();
          setPhase("idle");
        }
      }
    },
    [canConnect, disconnect, reset, send],
  );
  function navigate(target: string, install?: () => Promise<BrowserStatus>) {
    if (phase === "connected") {
      editing.current = false;
      setNotice("");
      setAddress(target);
      send({ type: "navigate", url: target });
    } else if (phase === "idle") {
      void connect(target, install);
    }
  }
  return {
    tabs,
    display,
    nativeDisplay,
    graphicalPeer,
    graphical: nativeDisplay || windowDisplay,
    instance,
    activeTab,
    connect,
    canvas,
    keyboard,
    phase,
    loading,
    address,
    setAddress,
    history,
    notice,
    setNotice,
    send,
    navigate,
    disconnect,
    secure,
    url,
    editing,
  };
}

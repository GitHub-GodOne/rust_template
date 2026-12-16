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
type Status =
  | { type: "location"; url: string; back: boolean; forward: boolean }
  | { type: "ready" }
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
    case "idle":
      return t("长时间未操作，远程浏览器已关闭");
    case "revoked":
      return t("连接已被关闭或登录已失效");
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
  const socket = useRef<WebSocket>();
  const painter = useRef<ReturnType<typeof framePainter>>();
  const generation = useRef(0);
  const [phase, setPhase] = useState<Phase>("idle");
  const [loading, setLoading] = useState(false);
  const [notice, setNotice] = useState("");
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
    ws?.close();
    painter.current?.dispose();
    painter.current = undefined;
    keyboard.current?.blur();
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
    if (phase !== "connected" || !field || !display) return;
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
    observer.observe(display);
    document.addEventListener("visibilitychange", update);
    update();
    return () => {
      detach();
      observer.disconnect();
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", update);
    };
  }, [phase, visible, send]);

  const navigate = async (
    target: string,
    refreshInstall?: () => Promise<BrowserStatus>,
  ) => {
    setNotice("");
    editing.current = false;
    setAddress(target);
    url.current = target;
    setSecure(false);
    if (phase === "connected") {
      send({ type: "navigate", url: target });
      return;
    }
    if (phase === "connecting" || !canConnect) return;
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
        if (!status.available || !target) {
          setPhase("idle");
          return;
        }
      }
      const result = await browserTicket();
      if (generation.current !== current || !canvas.current) return;
      const ws = openBrowserSocket(result.ticket);
      socket.current = ws;
      painter.current = framePainter(canvas.current);
      timer.current = window.setTimeout(
        () => disconnect(describe("startup_timeout")),
        30000,
      );
      ws.onclose = () => {
        if (socket.current === ws) disconnect(describe("closed"));
      };
      ws.onmessage = (event) => {
        if (socket.current !== ws) return;
        if (event.data instanceof Blob) {
          painter.current?.show(event.data);
          return;
        }
        const msg = JSON.parse(event.data) as Status;
        switch (msg.type) {
          case "ready": {
            window.clearTimeout(timer.current);
            setPhase("connected");
            const size = canvas.current && viewport(canvas.current);
            if (size) send(size);
            send({ type: "navigate", url: target });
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
              describe(msg.code) + (msg.reference ? ` · ${msg.reference}` : ""),
            );
            break;
        }
      };
    } catch {
      // The API client handles authorization and password confirmation errors.
      if (current === generation.current) {
        reset();
        setPhase("idle");
      }
    }
  };
  return {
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

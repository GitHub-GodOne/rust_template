import { FullscreenExitOutlined, FullscreenOutlined } from "@ant-design/icons";
import { Button, Tooltip } from "antd";
import {
  type RefObject,
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { t } from "../../../i18n";
import { useShortcut } from "../../../layouts/shortcuts/ShortcutProvider";
import { fullscreenController } from "./fullscreen";
import "./fullscreen.css";

export function useRemoteFullscreen(
  enabled: boolean,
  target?: RefObject<HTMLElement>,
) {
  const [full, setFull] = useState(false);
  const controller = useRef<ReturnType<typeof fullscreenController>>();
  useLayoutEffect(() => {
    if (!enabled) {
      setFull(false);
      return;
    }
    // Ant Design mounts drawers, confirmations and dropdowns under body.
    // Fullscreen the document so they remain usable above the workspace.
    const element = target ? target.current : document.documentElement;
    if (!element) return;
    const instance = fullscreenController(element, setFull);
    controller.current = instance;
    return () => {
      controller.current = undefined;
      instance.dispose();
    };
  }, [enabled, target]);

  const active = enabled && full;
  useLayoutEffect(() => {
    if (!active) return;
    if (!target) document.body.classList.add("remote-workspace-full");
    const resize = () => window.dispatchEvent(new Event("resize"));
    const frame = requestAnimationFrame(resize);
    return () => {
      cancelAnimationFrame(frame);
      if (!target) document.body.classList.remove("remote-workspace-full");
      requestAnimationFrame(resize);
    };
  }, [active, target]);
  const toggle = useCallback(() => controller.current?.toggle(), []);
  useShortcut("remoteFullscreen", toggle, enabled);
  return { full: active, toggle };
}

export function RemoteFullscreenButton({
  full,
  toggle,
  mobile,
}: ReturnType<typeof useRemoteFullscreen> & { mobile?: boolean }) {
  const title = full ? t("退出全屏") : t("全屏显示");
  return (
    <Tooltip title={title}>
      <Button
        type="text"
        size={mobile ? "middle" : "small"}
        icon={full ? <FullscreenExitOutlined /> : <FullscreenOutlined />}
        aria-label={title}
        aria-pressed={full}
        onClick={toggle}
      />
    </Tooltip>
  );
}

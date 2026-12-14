import { LeftOutlined, RightOutlined } from "@ant-design/icons";
import { type RefObject, useEffect, useRef, useState } from "react";
import { t } from "../../../i18n";
import { useShortcut } from "../../../layouts/shortcuts/ShortcutProvider";

const singlePane = "(max-width: 768px), (hover: none) and (pointer: coarse)";
const initial = { width: 300, collapsed: false };
type Layout = typeof initial;

function readLayout(key: string): Layout {
  try {
    const value = JSON.parse(localStorage.getItem(key) ?? "null");
    return {
      width: Number.isFinite(value?.width)
        ? Math.max(120, Math.min(620, value.width))
        : initial.width,
      collapsed: value?.collapsed === true,
    };
  } catch {
    return initial;
  }
}

export function ConversationDivider({
  root,
  user,
}: { root: RefObject<HTMLDivElement>; user: string }) {
  const key = `gpt-images:im-layout:${user}`;
  const [layout, setLayout] = useState(() => readLayout(key));
  const [compact, setCompact] = useState(
    () => window.matchMedia(singlePane).matches,
  );
  const [space, setSpace] = useState(800);
  const [dragWidth, setDragWidth] = useState<number | null>(null);
  const drag = useRef<{
    id: number;
    start: number;
    width: number;
    scale: number;
    latest: number;
  } | null>(null);
  const min = Math.min(190, Math.floor(space * 0.45));
  const max = Math.max(min, Math.min(620, space - 280));
  const clamp = (value: number) =>
    Math.round(Math.max(min, Math.min(max, value)));
  const width = clamp(dragWidth ?? layout.width);
  const save = (value: Layout) => {
    setLayout(value);
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {
      /* Session-only layout. */
    }
  };
  const toggle = () => save({ ...layout, collapsed: !layout.collapsed });
  useShortcut("chatList", toggle, !compact);

  useEffect(() => {
    const el = root.current;
    if (!el) return;
    const media = window.matchMedia(singlePane);
    const measure = () => setSpace(el.clientWidth);
    const mode = () => {
      setCompact(media.matches);
      setDragWidth(null);
      drag.current = null;
    };
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    measure();
    media.addEventListener("change", mode);
    return () => {
      observer.disconnect();
      media.removeEventListener("change", mode);
    };
  }, [root]);
  useEffect(() => {
    const el = root.current;
    if (!el) return;
    el.style.setProperty("--im-list-width", `${width}px`);
    el.classList.toggle("im-list-collapsed", !compact && layout.collapsed);
    return () => {
      el.style.removeProperty("--im-list-width");
      el.classList.remove("im-list-collapsed");
    };
  }, [root, width, compact, layout.collapsed]);

  if (compact) return null;
  const title = layout.collapsed ? t("展开好友列表") : t("收起好友列表");
  return (
    <div className="im-divider">
      {!layout.collapsed && (
        <div
          role="separator"
          tabIndex={0}
          aria-orientation="vertical"
          aria-controls="im-friends"
          aria-label={t("调整好友列表宽度")}
          aria-valuemin={min}
          aria-valuemax={max}
          aria-valuenow={width}
          className="im-resize-handle"
          onPointerDown={(event) => {
            const el = root.current;
            if (!el || event.button !== 0 || !event.isPrimary) return;
            event.preventDefault();
            event.currentTarget.setPointerCapture(event.pointerId);
            drag.current = {
              id: event.pointerId,
              start: event.clientX,
              width,
              latest: width,
              scale: el.offsetWidth / el.getBoundingClientRect().width,
            };
          }}
          onPointerMove={(event) => {
            const state = drag.current;
            if (!state || state.id !== event.pointerId) return;
            state.latest = clamp(
              state.width + (event.clientX - state.start) * state.scale,
            );
            setDragWidth(state.latest);
          }}
          onPointerUp={(event) => {
            if (drag.current?.id !== event.pointerId) return;
            save({ ...layout, width: drag.current.latest });
            drag.current = null;
            setDragWidth(null);
          }}
          onLostPointerCapture={() => {
            drag.current = null;
            setDragWidth(null);
          }}
          onKeyDown={(event) => {
            if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key))
              return;
            event.preventDefault();
            const next =
              event.key === "Home"
                ? min
                : event.key === "End"
                  ? max
                  : width + (event.key === "ArrowRight" ? 16 : -16);
            save({ ...layout, width: clamp(next) });
          }}
        />
      )}
      <button
        type="button"
        className="im-divider-toggle"
        title={title}
        aria-label={title}
        aria-controls="im-friends"
        aria-expanded={!layout.collapsed}
        onClick={toggle}
      >
        {layout.collapsed ? <RightOutlined /> : <LeftOutlined />}
      </button>
    </div>
  );
}

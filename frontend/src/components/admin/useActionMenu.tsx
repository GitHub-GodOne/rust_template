import { Dropdown, type MenuProps } from "antd";
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";

type Anchor<K> = { x: number; y: number; key: K };

export function useActionMenu<K>() {
  const [anchor, setAnchor] = useState<Anchor<K> | null>(null);
  useEffect(() => {
    if (!anchor) return;
    const dismiss = () => setAnchor(null);
    const scroll = (event: Event) => {
      if (
        !(
          event.target instanceof Element &&
          event.target.closest(".ant-dropdown")
        )
      )
        dismiss();
    };
    const keydown = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") dismiss();
    };
    window.addEventListener("resize", dismiss);
    window.addEventListener("wheel", scroll, true);
    window.addEventListener("touchmove", scroll, true);
    window.addEventListener("keydown", keydown);
    return () => {
      window.removeEventListener("resize", dismiss);
      window.removeEventListener("wheel", scroll, true);
      window.removeEventListener("touchmove", scroll, true);
      window.removeEventListener("keydown", keydown);
    };
  }, [anchor]);
  function popup(
    items: MenuProps["items"],
    keepOpen?: (key: string) => boolean,
  ) {
    if (!anchor || !items?.length) return null;
    return createPortal(
      <Dropdown
        key={`${anchor.x}:${anchor.y}`}
        open
        autoFocus
        trigger={["click"]}
        onOpenChange={(open, info) => {
          if (!open && info.source !== "menu") setAnchor(null);
        }}
        menu={{
          items,
          multiple: Boolean(keepOpen),
          selectable: false,
          onClick: ({ key }) => {
            if (!keepOpen?.(key)) setAnchor(null);
          },
        }}
      >
        <span
          aria-hidden="true"
          style={{
            position: "fixed",
            left: anchor.x,
            top: anchor.y,
            width: 1,
            height: 1,
            pointerEvents: "none",
          }}
        />
      </Dropdown>,
      document.body,
    );
  }
  return { anchor, open: setAnchor, popup };
}

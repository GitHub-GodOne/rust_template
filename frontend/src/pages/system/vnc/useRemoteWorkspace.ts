import { type RefObject, useLayoutEffect, useRef } from "react";

export function useRemoteWorkspace(
  workspace: RefObject<HTMLDivElement>,
  visible: boolean,
) {
  const page = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const root = page.current;
    const area = workspace.current;
    if (!visible || !root || !area) return;
    const viewport = window.visualViewport;
    const measure = () => {
      root.style.setProperty(
        "--remote-visible-height",
        `${viewport?.height ?? window.innerHeight}px`,
      );
      root.style.setProperty(
        "--remote-visible-top",
        `${viewport?.offsetTop ?? 0}px`,
      );
      area.style.setProperty(
        "--vnc-workspace-top",
        `${Math.max(0, Math.round(area.getBoundingClientRect().top))}px`,
      );
    };
    measure();
    viewport?.addEventListener("resize", measure);
    viewport?.addEventListener("scroll", measure);
    window.addEventListener("resize", measure);
    return () => {
      viewport?.removeEventListener("resize", measure);
      viewport?.removeEventListener("scroll", measure);
      window.removeEventListener("resize", measure);
    };
  }, [visible, workspace]);
  return page;
}

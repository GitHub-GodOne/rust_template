import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Modal, Spin } from "antd";
import {
  type ReactNode,
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { fetchPreference, savePreference } from "../../api/preferences";
import { t } from "../../i18n";
import { useMenuDestinations } from "../useMenuDestinations";
import { ShortcutSettings } from "./ShortcutSettings";
import {
  type ActionId,
  type ShortcutAction,
  type ShortcutConfig,
  actions,
  bindingFor,
  eventChord,
  normalizeConfig,
} from "./bindings";
import { pageTools, toolPrefix } from "./pageActions";

type Handler = () => void;
const Registry = createContext<Map<ActionId, Handler> | null>(null);
const OpenSettings = createContext<Handler>(() => {});
export const useOpenShortcutSettings = () => useContext(OpenSettings);

// Register only while the action is available, including on kept-alive pages.
export function useShortcut(id: ActionId, handler: Handler, available = true) {
  const registry = useContext(Registry);
  useLayoutEffect(() => {
    if (!registry || !available) return;
    registry.set(id, handler);
    return () => {
      registry.delete(id);
    };
  }, [id, handler, registry, available]);
}

const preference = "keyboard_shortcuts";

export function ShortcutProvider({
  user,
  children,
}: { user?: string; children: ReactNode }) {
  const registry = useRef(new Map<ActionId, Handler>()).current;
  const [open, setOpen] = useState(false);
  const { pathname } = useLocation();
  const [tools, setTools] = useState<ShortcutAction[]>([]);
  const show = useCallback(() => {
    setTools(
      Array.from(pageTools(pathname).values(), ({ id, label }) => ({
        id,
        label,
      })),
    );
    setOpen(true);
  }, [pathname]);
  const cache = useQueryClient();
  const queryKey = [preference, user];
  const query = useQuery({
    queryKey,
    enabled: !!user,
    queryFn: async () =>
      normalizeConfig((await fetchPreference(preference)).value),
    staleTime: 60_000,
  });
  const destinations = useMenuDestinations();
  const catalog = useMemo<ShortcutAction[]>(
    () => [
      ...actions,
      ...destinations
        .filter((item) => item.path.startsWith("/admin/"))
        .map((item) => ({ id: `page:${item.path}`, label: item.label })),
    ],
    [destinations],
  );
  const navigate = useNavigate();
  const config = query.data;
  useEffect(() => {
    if (!config?.enabled || open) return;
    const keys = new Map<string, string>();
    for (const action of catalog) {
      const key = bindingFor(config, action);
      if (key && !keys.has(key)) keys.set(key, action.id);
    }
    for (const [id, key] of Object.entries(config.bindings)) {
      if (key && id.startsWith(toolPrefix(pathname)) && !keys.has(key))
        keys.set(key, id);
    }
    const consumed = new Set<string>();
    const keydown = (event: KeyboardEvent) => {
      if (consumed.has(event.code) && event.repeat) {
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      const chord = eventChord(event);
      const id = chord && keys.get(chord);
      if (!id || event.repeat || event.defaultPrevented) return;
      if (
        event.target instanceof HTMLInputElement &&
        event.target.type === "password"
      )
        return;
      const dialogOpen = Array.from(
        document.querySelectorAll<HTMLElement>(
          '[role="dialog"], [aria-modal="true"]',
        ),
      ).some(
        (dialog) =>
          dialog.getClientRects().length &&
          !(id === "sidebar" && dialog.closest(".admin-mobile-drawer")),
      );
      if (dialogOpen) return;
      let run = registry.get(id as ActionId);
      if (id.startsWith("tool:")) {
        const button = pageTools(pathname).get(id)?.button;
        if (
          !button ||
          button.disabled ||
          button.getAttribute("aria-disabled") === "true" ||
          button.classList.contains("ant-btn-loading")
        )
          return;
        run = () => button.click();
      } else if (id.startsWith("page:")) {
        run = () => navigate(id.slice(5));
      } else if (id === "settings") {
        run = show;
      }
      if (!run) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      consumed.add(event.code);
      run();
    };
    const keyup = (event: KeyboardEvent) => {
      if (!consumed.delete(event.code)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    const clear = () => consumed.clear();
    window.addEventListener("keydown", keydown, true);
    window.addEventListener("keyup", keyup, true);
    window.addEventListener("blur", clear);
    return () => {
      window.removeEventListener("keydown", keydown, true);
      window.removeEventListener("keyup", keyup, true);
      window.removeEventListener("blur", clear);
    };
  }, [catalog, config, navigate, open, pathname, registry, show]);
  const save = async (draft: ShortcutConfig) => {
    const result = await savePreference(preference, draft);
    cache.setQueryData(queryKey, normalizeConfig(result.value));
  };
  return (
    <Registry.Provider value={registry}>
      <OpenSettings.Provider value={show}>
        {children}
        {open &&
          (config ? (
            <ShortcutSettings
              actions={[...tools, ...catalog]}
              initial={config}
              onSave={save}
              onClose={() => setOpen(false)}
            />
          ) : (
            <Modal
              open
              title={t("快捷键设置")}
              footer={null}
              onCancel={() => setOpen(false)}
            >
              {query.isError ? (
                <Button onClick={() => void query.refetch()}>
                  {t("重新加载")}
                </Button>
              ) : (
                <Spin />
              )}
            </Modal>
          ))}
      </OpenSettings.Provider>
    </Registry.Provider>
  );
}

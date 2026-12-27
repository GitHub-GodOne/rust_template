import { t } from "../../i18n";

export type ShortcutAction = { id: string; label: string; defaultKey?: string };

const chord = (letter: string) => `Mod+Alt+Shift+${letter}`;
export const actions = [
  { id: "search", label: t("搜索菜单"), defaultKey: chord("K") },
  { id: "sidebar", label: t("展开或收起导航"), defaultKey: chord("M") },
  { id: "language", label: t("切换语言"), defaultKey: chord("L") },
  { id: "dock", label: t("展开或收起 Dock"), defaultKey: chord("D") },
  {
    id: "remoteFullscreen",
    label: t("远程桌面、SSH 与浏览器全屏"),
    defaultKey: chord("F"),
  },
  { id: "chatList", label: t("展开或收起好友列表"), defaultKey: chord("C") },
  { id: "chatNew", label: t("发起单聊") },
  { id: "theme", label: t("切换外观") },
  { id: "zoomIn", label: t("放大页面") },
  { id: "zoomOut", label: t("缩小页面") },
  { id: "zoomReset", label: t("重置页面缩放") },
  { id: "settings", label: t("快捷键设置") },
] as const satisfies readonly ShortcutAction[];

export type ActionId = (typeof actions)[number]["id"];
export type ShortcutConfig = {
  enabled: boolean;
  bindings: Record<string, string | null>;
};
export const defaults: ShortcutConfig = { enabled: true, bindings: {} };

// Mod is Ctrl on Windows/Linux and Command on macOS, including synced bindings.
export const isMac =
  typeof navigator !== "undefined" &&
  /Mac|iPad|iPhone/.test(navigator.platform);
export function formatKey(key: string) {
  return key
    .replace("Mod", isMac ? "⌘" : "Ctrl")
    .replace("Alt", isMac ? "Option" : "Alt");
}

const chordPattern = /^(Mod\+)?(Alt\+)?(Shift\+)?([A-Z0-9]|F2|F8|F9)$/;
const reserved = new Set([
  ...Array.from("0123456789ACDFGHJKLNOPQRSTUVWXZ", (key) => `Mod+${key}`),
  "Alt+D",
  "Alt+F",
  "Alt+E",
  "Mod+Alt+I",
  "Mod+Alt+J",
  "Mod+Alt+U",
  "Mod+Shift+A",
  "Mod+Shift+B",
  "Mod+Shift+C",
  "Mod+Shift+D",
  "Mod+Shift+I",
  "Mod+Shift+J",
  "Mod+Shift+K",
  "Mod+Shift+N",
  "Mod+Shift+P",
  "Mod+Shift+R",
  "Mod+Shift+S",
  "Mod+Shift+T",
  "Mod+Shift+W",
  "Mod+Shift+Z",
]);

export function validChord(key: string) {
  const parts = chordPattern.exec(key);
  return (
    !!parts &&
    !!(
      parts[1] ||
      parts[2] ||
      (parts[4].startsWith("F") && parts[4].length > 1)
    ) &&
    !reserved.has(key)
  );
}

export function eventChord(event: KeyboardEvent, mac = isMac) {
  if (
    event.isComposing ||
    event.keyCode === 229 ||
    event.getModifierState?.("AltGraph")
  )
    return null;
  if (mac ? event.ctrlKey : event.metaKey) return null;
  const letter = /^(?:Key([A-Z])|Digit([0-9])|(F2|F8|F9))$/.exec(event.code);
  if (!letter) return null;
  const key =
    [mac ? event.metaKey : event.ctrlKey, event.altKey, event.shiftKey]
      .map((on, i) => (on ? ["Mod+", "Alt+", "Shift+"][i] : ""))
      .join("") + (letter[1] || letter[2] || letter[3]);
  return validChord(key) ? key : null;
}

export function normalizeConfig(raw: unknown): ShortcutConfig {
  if (!raw || typeof raw !== "object") return defaults;
  const { enabled, bindings } = raw as Partial<ShortcutConfig>;
  const clean: ShortcutConfig = { enabled: enabled !== false, bindings: {} };
  if (!bindings || typeof bindings !== "object" || Array.isArray(bindings))
    return clean;
  for (const [id, key] of Object.entries(bindings)) {
    if (
      !actions.some((action) => action.id === id) &&
      !id.startsWith("page:/admin/") &&
      !id.startsWith("tool:/admin/")
    )
      continue;
    if (key === null || (typeof key === "string" && validChord(key)))
      clean.bindings[id] = key;
  }
  return clean;
}

export function bindingFor(config: ShortcutConfig, action: ShortcutAction) {
  return Object.hasOwn(config.bindings, action.id)
    ? config.bindings[action.id]
    : (action.defaultKey ?? null);
}

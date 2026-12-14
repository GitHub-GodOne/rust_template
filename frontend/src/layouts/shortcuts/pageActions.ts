import { t } from "../../i18n";
import translations from "../../i18n/en.json";

export function toolPrefix(path: string) {
  return `tool:${path.replace(/\/$/, "")}#`;
}

// Use only author-supplied, translated command names for unannotated toolbars.
// File names, table rows and other user data must never become saved commands.
const english: Record<string, string> = translations;
const knownLabels = new Set(Object.values(english));
const toolbarButtons = [
  ".admin-content button[data-shortcut-action]",
  '.admin-content :is([role="toolbar"], [class*="toolbar"], header, .im-sidebar-head, .im-tools, .vnc-window-actions, .sh-overview-actions) button.ant-btn',
].join(",");

// Operate the same visible button as a mouse user. A permission change,
// disabled action, hidden keep-alive page or ambiguous target wins over the binding.
export function pageTools(path: string) {
  const result = new Map<
    string,
    { id: string; label: string; button: HTMLButtonElement }
  >();
  const duplicates = new Set<string>();
  for (const button of Array.from(
    document.querySelectorAll<HTMLButtonElement>(toolbarButtons),
  )) {
    if (
      !button.getClientRects().length ||
      button.closest('[hidden], tr, [role="row"], [role="dialog"]')
    )
      continue;
    const raw =
      button.getAttribute("aria-label") ||
      button.title ||
      button.textContent?.trim();
    const label = raw?.replace(
      /^([\u3400-\u9fff])\s+([\u3400-\u9fff])$/,
      "$1$2",
    );
    if (!label) continue;
    const translated = Object.hasOwn(english, label) ? english[label] : label;
    const name =
      button.dataset.shortcutAction ??
      (knownLabels.has(translated) ? `label-${translated}` : null);
    if (!name) continue;
    const id = toolPrefix(path) + name;
    if (result.has(id)) duplicates.add(id);
    result.set(id, { id, label: t("当前页面 · {0}", label), button });
  }
  for (const id of duplicates) result.delete(id);
  return result;
}

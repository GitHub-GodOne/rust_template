import { TranslationOutlined } from "@ant-design/icons";
import { Button, Dropdown } from "antd";
import { useState } from "react";
import { savePreference } from "../api/preferences";
import {
  LOCALES,
  type Locale,
  applyAccountLocale,
  chooseGuestLocale,
  locale,
  t,
} from "../i18n";
import { useAuthStore } from "../stores/auth";
import { useShortcut } from "../layouts/shortcuts/ShortcutProvider";
import { reportError } from "../utils/diagnostics";
import "../i18n/i18n.css";

/** Language picker; switching reloads the page in the chosen language. */
export function LanguageSwitch({
  className,
  accountId,
}: { className?: string; accountId?: string }) {
  const [saving, setSaving] = useState(false);
  const choose = async (next: Locale) => {
    if (!accountId) {
      chooseGuestLocale(next);
      return;
    }
    setSaving(true);
    try {
      await savePreference("language", { locale: next });
      if (useAuthStore.getState().user?.pid === accountId)
        applyAccountLocale(accountId, next);
    } catch (error) {
      reportError(error);
    } finally {
      setSaving(false);
    }
  };
  useShortcut("language", () => void choose(locale === "en-US" ? "zh-CN" : "en-US"), !!accountId && !saving);
  const current = LOCALES.find((item) => item.value === locale) ?? LOCALES[0];
  return (
    <Dropdown
      trigger={["click"]}
      placement="bottomRight"
      menu={{
        selectable: true,
        selectedKeys: [locale],
        items: LOCALES.map((item) => ({ key: item.value, label: item.label })),
        onClick: ({ key }) => void choose(key as Locale),
      }}
    >
      <Button
        loading={saving}
        type="text"
        className={["language-switch", className].filter(Boolean).join(" ")}
        icon={<TranslationOutlined />}
        title={t("切换语言")}
        aria-label={t("切换语言")}
      >
        <span className="language-switch-label">{current.short}</span>
      </Button>
    </Dropdown>
  );
}

import { Button, Input, Modal, Switch } from "antd";
import { useState } from "react";
import { t } from "../../i18n";
import { reportError } from "../../utils/diagnostics";
import {
  type ShortcutAction,
  type ShortcutConfig,
  bindingFor,
  defaults,
  eventChord,
  formatKey,
} from "./bindings";
import "./shortcuts.css";

type Props = {
  actions: ShortcutAction[];
  initial: ShortcutConfig;
  onSave: (value: ShortcutConfig) => Promise<void>;
  onClose: () => void;
};

export function ShortcutSettings({ actions, initial, onSave, onClose }: Props) {
  const [draft, setDraft] = useState(initial);
  const [filter, setFilter] = useState("");
  const [recording, setRecording] = useState<string | null>(null);
  const [hint, setHint] = useState("");
  const [saving, setSaving] = useState(false);
  const assign = (id: string, chord: string | null) => {
    const conflict =
      chord &&
      actions.find(
        (action) => action.id !== id && bindingFor(draft, action) === chord,
      );
    if (conflict) {
      setHint(t("该组合已用于「{0}」", conflict.label));
      return;
    }
    if (chord && !id.startsWith("tool:")) {
      const other = Object.entries(draft.bindings).find(
        ([name, value]) =>
          name !== id &&
          value === chord &&
          !actions.some((action) => action.id === name),
      );
      if (other) {
        setHint(
          t("该组合已用于「{0}」", other[0].replace(/^(page|tool):/, "")),
        );
        return;
      }
    }
    setDraft((value) => ({
      ...value,
      bindings: { ...value.bindings, [id]: chord },
    }));
    setRecording(null);
    setHint("");
  };
  const save = async () => {
    setSaving(true);
    try {
      await onSave(draft);
      onClose();
    } catch (error) {
      reportError(error);
    } finally {
      setSaving(false);
    }
  };
  return (
    <Modal
      open
      title={t("快捷键设置")}
      onCancel={saving ? undefined : onClose}
      keyboard={!recording && !saving}
      maskClosable={!saving}
      width={620}
      footer={
        <div className="shortcut-footer">
          <Button
            disabled={saving}
            onClick={() => {
              setDraft(defaults);
              setRecording(null);
              setHint("");
            }}
          >
            {t("恢复默认")}
          </Button>
          <Button type="primary" loading={saving} onClick={() => void save()}>
            {t("保存")}
          </Button>
        </div>
      }
    >
      <div className="shortcut-master">
        <label htmlFor="shortcut-master">{t("启用快捷键")}</label>
        <Switch
          id="shortcut-master"
          checked={draft.enabled}
          onChange={(enabled) => setDraft({ ...draft, enabled })}
        />
      </div>
      <Input
        allowClear
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        placeholder={t("搜索操作或页面")}
        aria-label={t("搜索操作或页面")}
      />
      <div className="shortcut-rows">
        {actions
          .filter((action) =>
            action.label.toLowerCase().includes(filter.trim().toLowerCase()),
          )
          .map((action) => {
            const key = bindingFor(draft, action);
            const active = recording === action.id;
            return (
              <div className="shortcut-row" key={action.id}>
                <span>{action.label}</span>
                <Button
                  size="small"
                  type={active ? "primary" : "default"}
                  disabled={!draft.enabled || saving}
                  aria-label={t("设置「{0}」的快捷键", action.label)}
                  aria-pressed={active}
                  onClick={() => {
                    setRecording(action.id);
                    setHint("");
                  }}
                  onBlur={() => {
                    setRecording(null);
                    setHint("");
                  }}
                  onKeyDown={(e) => {
                    if (!active || e.key === "Tab") return;
                    e.preventDefault();
                    e.stopPropagation();
                    if (e.key === "Escape") {
                      setRecording(null);
                      setHint("");
                      return;
                    }
                    if (
                      ["Shift", "Alt", "Meta", "Control"].includes(e.key) ||
                      e.repeat
                    )
                      return;
                    const chord = eventChord(e.nativeEvent);
                    if (chord) assign(action.id, chord);
                    else
                      setHint(
                        t(
                          "请使用带 Ctrl、⌘ 或 Alt 的字母或数字组合，也可使用 F2、F8、F9。请避开常用保留键。",
                        ),
                      );
                  }}
                >
                  {active
                    ? t("请按组合键")
                    : key
                      ? formatKey(key)
                      : t("未设置")}
                </Button>
                <Button
                  type="text"
                  size="small"
                  disabled={!key || !draft.enabled || saving}
                  aria-label={t("清除「{0}」的快捷键", action.label)}
                  onClick={() => assign(action.id, null)}
                >
                  {t("清除")}
                </Button>
              </div>
            );
          })}
      </div>
      <output className="shortcut-hint">
        {hint || t("点击组合键可重新录入，Esc 取消。")}
      </output>
    </Modal>
  );
}

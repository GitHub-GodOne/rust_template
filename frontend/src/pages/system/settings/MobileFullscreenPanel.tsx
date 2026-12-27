import { SearchOutlined } from "@ant-design/icons";
import { useQueryClient } from "@tanstack/react-query";
import { Button, Input, Spin, Switch, message } from "antd";
import { useState } from "react";
import { savePreference } from "../../../api/preferences";
import {
  type AdminMenuItem,
  defaultAdminMenus,
  mergeMenuItems,
} from "../../../app/menu";
import { transactionLabel } from "../../../app/transactionCode";
import { t, tData } from "../../../i18n";
import {
  type FullscreenOptions,
  fullscreenEnabled,
  fullscreenKey,
  fullscreenPath,
  useMobileFullscreen,
} from "../../../layouts/mobileFullscreen";
import { useAuthStore } from "../../../stores/auth";
import { reportError } from "../../../utils/diagnostics";

export function MobileFullscreenPanel() {
  const { query, queryKey } = useMobileFullscreen();
  const cache = useQueryClient();
  const menus = useAuthStore((s) => s.menus);
  const codes = useAuthStore((s) => s.transactionCodes);
  const allowed = useAuthStore((s) => s.hasPermission);
  const [draft, setDraft] = useState<FullscreenOptions>();
  const [search, setSearch] = useState("");
  const [saving, setSaving] = useState(false);
  if (query.isError)
    return (
      <Button onClick={() => void query.refetch()}>{t("重新加载")}</Button>
    );
  if (!query.data) return <Spin />;
  const pages = new Map<string, string>();
  function collect(items: AdminMenuItem[]) {
    for (const item of items) {
      if (!allowed(item.permission ?? item.permission_code)) continue;
      if (item.children?.length) collect(item.children);
      if (!item.path?.startsWith("/admin/") || item.children?.length) continue;
      const path = fullscreenPath(item.path);
      if (path === "/admin/dashboard") continue;
      pages.set(
        path,
        transactionLabel(path, item.key, tData(item.label), codes),
      );
    }
  }
  collect(mergeMenuItems(menus, defaultAdminMenus));
  if (!pages.has("/admin/system/settings"))
    pages.set("/admin/system/settings", t("系统设置"));
  pages.set("/admin/profile", t("个人中心"));
  const options = draft ?? query.data;
  async function save() {
    setSaving(true);
    try {
      const result = await savePreference(fullscreenKey, options);
      cache.setQueryData(queryKey, result.value);
      setDraft(undefined);
      message.success(t("已保存"));
    } catch (error) {
      reportError(t("保存失败"), error);
    } finally {
      setSaving(false);
    }
  }
  const matches = [...pages].filter(([, label]) =>
    label.toLowerCase().includes(search.trim().toLowerCase()),
  );
  return (
    <div className="fullscreen-settings">
      <div className="fullscreen-actions">
        <Input
          prefix={<SearchOutlined />}
          placeholder={t("请输入交易码或菜单名称")}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          allowClear
        />
        <Button disabled={saving} onClick={() => setDraft({})}>
          {t("恢复默认")}
        </Button>
        <Button
          type="primary"
          loading={saving}
          disabled={!draft}
          onClick={save}
        >
          {t("保存")}
        </Button>
      </div>
      <div className="fullscreen-options">
        {matches.map(([path, label]) => (
          <div className="fullscreen-option" key={path}>
            <span>{label}</span>
            <Switch
              aria-label={label}
              disabled={saving}
              checked={fullscreenEnabled(path, options)}
              onChange={(value) => setDraft({ ...options, [path]: value })}
            />
          </div>
        ))}
      </div>
      {!matches.length && t("暂无数据")}
    </div>
  );
}

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Card, Empty, Modal, Select, Spin } from "antd";
import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { fetchPreference, savePreference } from "../../api/preferences";
import { defaultAdminMenus, mergeMenuItems } from "../../app/menu";
import { collectMenuDestinations } from "../../app/menuDestinations";
import { t } from "../../i18n";
import { renderMenuIcon } from "../../layouts/icons";
import { useAuthStore } from "../../stores/auth";
import { quickEntryPaths } from "./homeOverview";

const preference = "home_transactions";
type Favorites = { menus: string[] };
export function HomeTransactions({ pid }: { pid: string }) {
  const menus = useAuthStore((s) => s.menus);
  const codes = useAuthStore((s) => s.transactionCodes);
  const permits = useAuthStore((s) => s.hasPermission);
  useAuthStore((s) => s.roles);
  useAuthStore((s) => s.permissions);
  const navigate = useNavigate();
  const cache = useQueryClient();
  const key = ["user-preference", pid, preference];
  const query = useQuery({
    queryKey: key,
    queryFn: () => fetchPreference<Favorites>(preference),
  });
  const [draft, setDraft] = useState<string[]>();
  const entries = collectMenuDestinations(
    menus.length ? mergeMenuItems(menus, defaultAdminMenus) : defaultAdminMenus,
    permits,
    codes,
  ).filter((e) => e.path !== "/admin/dashboard");
  const byKey = new Map(entries.map((e) => [e.menuKey, e]));
  const defaults = quickEntryPaths
    .flatMap((path) =>
      entries.filter((e) => e.path === path).map((e) => e.menuKey),
    )
    .slice(0, 8);
  const keys =
    query.data?.value?.menus ??
    (defaults.length ? defaults : entries.slice(0, 8).map((e) => e.menuKey));
  const visible = keys.flatMap((k) => byKey.get(k) ?? []);
  const write = useMutation({
    mutationFn: (value: Favorites) => savePreference(preference, value),
    onSuccess: (saved) => {
      cache.setQueryData(key, saved);
      setDraft(undefined);
    },
  });
  return (
    <Card
      className="admin-card home-card"
      title={t("常用交易")}
      extra={
        <Button
          size="small"
          disabled={!query.data}
          onClick={() => setDraft(visible.map((e) => e.menuKey))}
        >
          {t("设置常用交易")}
        </Button>
      }
    >
      {query.isPending ? (
        <Spin />
      ) : query.isError ? (
        <Button onClick={() => query.refetch()}>{t("重试")}</Button>
      ) : visible.length ? (
        <div className="home-transactions">
          {visible.map((e) => (
            <button
              type="button"
              className="home-shortcut"
              key={e.key}
              title={e.label}
              onClick={() => navigate(e.path)}
            >
              <span className="home-shortcut-icon" aria-hidden>
                {renderMenuIcon(e.icon)}
              </span>
              <span className="home-transaction-label">{e.label}</span>
            </button>
          ))}
        </div>
      ) : (
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description={t("暂无常用交易")}
        />
      )}
      <Modal
        open={draft !== undefined}
        title={t("设置常用交易")}
        confirmLoading={write.isPending}
        onCancel={() => {
          if (!write.isPending) setDraft(undefined);
        }}
        onOk={() => {
          if (draft)
            write.mutate({
              menus: [...draft, ...keys.filter((k) => !byKey.has(k))],
            });
        }}
      >
        <Select
          mode="multiple"
          style={{ width: "100%" }}
          value={draft}
          onChange={setDraft}
          optionFilterProp="label"
          disabled={write.isPending}
          placeholder={t("输入交易码或菜单名称")}
          options={entries.map((e) => ({ value: e.menuKey, label: e.label }))}
        />
      </Modal>
    </Card>
  );
}

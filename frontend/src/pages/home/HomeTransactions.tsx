import { ArrowDownOutlined, ArrowUpOutlined } from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Card, Empty, Modal, Select, Spin } from "antd";
import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { fetchPreference, savePreference } from "../../api/preferences";
import { defaultAdminMenus, mergeMenuItems } from "../../app/menu";
import { collectMenuDestinations } from "../../app/menuDestinations";
import { t } from "../../i18n";
import { moveListItem } from "../../layouts/dock/dockConfig";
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
  const [dragged, setDragged] = useState<string>();
  const [over, setOver] = useState<string>();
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
  const order =
    write.isPending && write.variables ? write.variables.menus : keys;
  const displayed = order.flatMap((k) => byKey.get(k) ?? []);
  function finishDrag() {
    setDragged(undefined);
    setOver(undefined);
  }
  function move(from: string, to: string) {
    if (write.isPending || from === to) return;
    const shown = visible.map((entry) => entry.menuKey);
    const sorted = moveListItem(shown, shown.indexOf(from), shown.indexOf(to));
    if (sorted === shown) return;
    let index = 0;
    write.mutate({
      menus: keys.map((key) => (byKey.has(key) ? sorted[index++] : key)),
    });
  }
  return (
    <Card
      className="admin-card home-card"
      title={t("常用交易")}
      extra={
        <Button
          size="small"
          disabled={!query.data || write.isPending}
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
          {displayed.map((e) => (
            <button
              type="button"
              className={
                over === e.menuKey && over !== dragged
                  ? "home-shortcut is-drop-target"
                  : "home-shortcut"
              }
              draggable={!write.isPending}
              onDragStart={(event) => {
                event.dataTransfer.effectAllowed = "move";
                event.dataTransfer.setData("text/plain", e.menuKey);
                setDragged(e.menuKey);
              }}
              onDragOver={(event) => {
                if (!dragged) return;
                event.preventDefault();
                event.dataTransfer.dropEffect = "move";
                setOver(e.menuKey);
              }}
              onDrop={(event) => {
                if (!dragged) return;
                event.preventDefault();
                move(dragged, e.menuKey);
                finishDrag();
              }}
              onDragEnd={finishDrag}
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
        <ol className="home-favorites-order">
          {draft?.map((key, index) => (
            <li key={key}>
              <span>{byKey.get(key)?.label}</span>
              <Button
                type="text"
                size="small"
                icon={<ArrowUpOutlined />}
                aria-label={t("上移")}
                disabled={write.isPending || index === 0}
                onClick={() => setDraft(moveListItem(draft, index, index - 1))}
              />
              <Button
                type="text"
                size="small"
                icon={<ArrowDownOutlined />}
                aria-label={t("下移")}
                disabled={write.isPending || index + 1 === draft.length}
                onClick={() => setDraft(moveListItem(draft, index, index + 1))}
              />
            </li>
          ))}
        </ol>
      </Modal>
    </Card>
  );
}

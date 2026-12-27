import {
  CopyOutlined,
  HistoryOutlined,
  SearchOutlined,
  SettingOutlined,
  UserOutlined,
} from "@ant-design/icons";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Avatar,
  Button,
  Drawer,
  Menu,
  type MenuProps,
  Modal,
  Popover,
  Switch,
} from "antd";
import { useState } from "react";
import { fetchPreference, savePreference } from "../api/preferences";
import { LanguageSwitch } from "../components/LanguageSwitch";
import { t } from "../i18n";
import { diagnostics, reportError } from "../utils/diagnostics";
import { NotificationBell } from "./NotificationBell";
import { RemoteAudioIndicator } from "./RemoteAudioIndicator";
import { ThemeSwitch } from "./ThemeSwitch";

const defaults = {
  search: true,
  history: false,
  notifications: true,
  theme: false,
  language: false,
};
type Preferences = typeof defaults;
const keys = Object.keys(defaults) as (keyof Preferences)[];
const desktopDefaults: Preferences = {
  search: true,
  history: true,
  notifications: true,
  theme: true,
  language: true,
};
type Bar = "mobile_header" | "desktop_header";
function useBar(key: Bar, pid?: string) {
  return useQuery({
    queryKey: [key, pid],
    enabled: !!pid,
    queryFn: async () => (await fetchPreference<Preferences>(key)).value,
    staleTime: 300000,
  });
}

export function HeaderActions({
  mobile,
  openTabs,
  accountId,
  name,
  menuItems,
  search,
}: {
  mobile: boolean;
  openTabs: () => void;
  accountId?: string;
  name?: string;
  menuItems: MenuProps["items"];
  search: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<Record<Bar, Preferences>>();
  const [saving, setSaving] = useState(false);
  const cache = useQueryClient();
  const phone = useBar("mobile_header", accountId);
  const desktop = useBar("desktop_header", accountId);
  const current = {
    mobile_header: { ...defaults, ...phone.data },
    desktop_header: { ...desktopDefaults, ...desktop.data },
  };
  const visible = mobile ? current.mobile_header : current.desktop_header;
  const customize = () => {
    if (phone.isError || desktop.isError) {
      void phone.refetch();
      void desktop.refetch();
      reportError(t("加载工具栏设置失败"), phone.error ?? desktop.error);
      return;
    }
    setDraft(current);
  };
  const labels = {
    search: t("搜索菜单"),
    history: t("错误记录"),
    notifications: t("通知"),
    theme: t("外观"),
    language: t("切换语言"),
  };
  const run = (action: () => void) => {
    setOpen(false);
    action();
  };
  const controls = {
    search: (
      <Button
        type="text"
        icon={<SearchOutlined />}
        className="admin-icon-button admin-menu-search-trigger"
        aria-label={labels.search}
        onClick={() => run(search)}
      />
    ),
    history: (
      <Button
        type="text"
        className="admin-icon-button"
        icon={<HistoryOutlined />}
        aria-label={labels.history}
        onClick={() => run(diagnostics.history)}
      />
    ),
    notifications: <NotificationBell mobile={mobile} />,
    theme: <ThemeSwitch />,
    language: <LanguageSwitch accountId={accountId} />,
  };
  async function save() {
    if (!draft || saving) return;
    setSaving(true);
    try {
      for (const key of ["mobile_header", "desktop_header"] as const) {
        if (keys.every((k) => draft[key][k] === current[key][k])) continue;
        const result = await savePreference(key, draft[key]);
        cache.setQueryData([key, accountId], result.value);
      }
      setDraft(undefined);
    } catch (error) {
      reportError(t("保存失败"), error);
    } finally {
      setSaving(false);
    }
  }

  const settingsButton = (
    <Button
      type="text"
      icon={<SettingOutlined />}
      disabled={phone.isLoading || desktop.isLoading}
      onClick={customize}
    >
      {t("顶部工具栏")}
    </Button>
  );
  const account = (
    <>
      <div className="mobile-account-actions">
        {keys
          .filter((k) => !visible[k])
          .map((k) => (
            <div key={k}>
              {controls[k]}
              <span>{labels[k]}</span>
            </div>
          ))}
      </div>
      {mobile && <RemoteAudioIndicator />}
      <Menu
        selectable={false}
        items={[
          ...(mobile
            ? [
                {
                  key: "open-tabs",
                  icon: <CopyOutlined />,
                  label: t("已打开的标签页"),
                  onClick: openTabs,
                },
              ]
            : [
                {
                  key: "toolbar",
                  icon: <SettingOutlined />,
                  label: t("顶部工具栏"),
                  onClick: customize,
                  disabled: phone.isLoading || desktop.isLoading,
                },
              ]),
          ...(menuItems ?? []),
        ]}
        onClick={() => setOpen(false)}
      />
    </>
  );
  const avatar = (
    <Button
      type="text"
      className="admin-user-button"
      aria-label={t("账户菜单")}
      onClick={mobile ? () => setOpen(true) : undefined}
    >
      <Avatar size={30} icon={<UserOutlined />} />
      {!mobile && (
        <span className="admin-user-name">{name ?? t("管理员")}</span>
      )}
    </Button>
  );
  return (
    <>
      <div
        className={
          mobile
            ? "mobile-toolbar-actions"
            : "admin-header-actions desktop-toolbar-actions"
        }
      >
        {keys
          .filter((key) => visible[key])
          .map((key) => (
            <span key={key}>{controls[key]}</span>
          ))}
        {!mobile && <RemoteAudioIndicator />}
        {mobile ? (
          avatar
        ) : (
          <Popover
            trigger="click"
            placement="bottomRight"
            arrow={false}
            open={open}
            onOpenChange={setOpen}
            forceRender
            overlayClassName="desktop-account-popover"
            content={account}
          >
            {avatar}
          </Popover>
        )}
      </div>
      {mobile && (
        <Drawer
          placement="bottom"
          height="min(84dvh, 660px)"
          title={name || t("账户菜单")}
          open={open}
          onClose={() => setOpen(false)}
          forceRender
          rootClassName="mobile-account"
          styles={{
            body: {
              padding: "4px 12px max(12px, env(safe-area-inset-bottom))",
            },
          }}
          extra={settingsButton}
        >
          {account}
        </Drawer>
      )}
      <Modal
        open={!!draft}
        title={t("顶部工具栏")}
        onCancel={() => setDraft(undefined)}
        onOk={() => void save()}
        confirmLoading={saving}
        okText={t("保存")}
        zIndex={1250}
        centered
        width={456}
      >
        <div className="mobile-header-setting toolbar-columns">
          <span />
          <strong>{t("手机端")}</strong>
          <strong>{t("桌面端")}</strong>
        </div>
        {keys.map((key) => (
          <div key={key} className="mobile-header-setting toolbar-columns">
            <span>{labels[key]}</span>
            {(["mobile_header", "desktop_header"] as const).map((bar) => (
              <Switch
                key={bar}
                aria-label={`${bar === "mobile_header" ? t("手机端") : t("桌面端")} · ${labels[key]}`}
                checked={draft?.[bar][key] ?? false}
                onChange={(checked) =>
                  setDraft(
                    (prev) =>
                      prev && {
                        ...prev,
                        [bar]: { ...prev[bar], [key]: checked },
                      },
                  )
                }
              />
            ))}
          </div>
        ))}
        <div className="toolbar-legend">{t("关闭的工具会移到头像菜单")}</div>
      </Modal>
    </>
  );
}

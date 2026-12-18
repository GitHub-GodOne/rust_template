import {
  CloseOutlined,
  GlobalOutlined,
  PlusOutlined,
  PoweroffOutlined,
  SettingOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Button, Modal, Spin, Switch, Tooltip } from "antd";
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router-dom";
import {
  type BrowserInstance,
  type BrowserSettings,
  closeBrowser,
  getWorkspace,
  saveBrowserSettings,
} from "../../../api/admin/remoteBrowser";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import type { useBrowserSession } from "./useBrowserSession";

type Session = ReturnType<typeof useBrowserSession>;

export function useWorkspace(
  session: Session,
  visible: boolean,
  enabled: boolean,
  available: boolean,
) {
  const owner = useAuthStore((state) => state.user?.pid);
  const [panel, setPanel] = useState<"settings" | "instances">();
  const workspace = useQuery({
    queryKey: ["browser-workspace", owner],
    queryFn: getWorkspace,
    enabled: visible && enabled,
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: true,
    refetchInterval: visible && panel === "instances" ? 2500 : false,
  });
  const { connect, phase, instance, disconnect } = session;
  const { refetch, data, isFetching } = workspace;
  const initialized = useRef(false);
  const key = `remote-browser:last:${owner}`;
  const settings = data?.settings;
  const instances = data?.instances ?? [];
  useEffect(() => {
    if (instance) sessionStorage.setItem(key, instance);
  }, [instance, key]);
  useEffect(() => {
    if (!visible) {
      initialized.current = false;
      setPanel(undefined);
      return;
    }
    if (!enabled || !available || !data || isFetching || initialized.current)
      return;
    if (
      phase !== "idle" ||
      !data.settings.cdp ||
      !data.settings.restore ||
      data.settings.clear_on_disconnect
    ) {
      initialized.current = true;
      return;
    }
    const last = sessionStorage.getItem(key);
    const candidate =
      data.instances.find(
        (row) => row.id === last && row.status !== "closing",
      ) ??
      data.instances.find(
        (row) => row.status === "detached" || row.status === "saved",
      );
    const timer = window.setTimeout(() => {
      initialized.current = true;
      if (candidate) void connect("", undefined, candidate.id);
    }, 100);
    return () => window.clearTimeout(timer);
  }, [visible, enabled, available, data, isFetching, phase, connect, key]);
  const previous = useRef(phase);
  useEffect(() => {
    const changed = phase !== previous.current;
    previous.current = phase;
    if (changed && phase !== "connecting" && enabled) void refetch();
  }, [phase, refetch, enabled]);
  function show(kind: "settings" | "instances") {
    setPanel(kind);
    void refetch();
  }
  const save = useMutation({
    mutationFn: saveBrowserSettings,
    onSuccess: async (result) => {
      if (!result.cdp && phase !== "idle") disconnect();
      await refetch();
      setPanel(undefined);
    },
  });
  const stop = useMutation({
    mutationFn: closeBrowser,
    onSuccess: async (_, { id, erase }) => {
      if (instance === id) disconnect();
      if (erase && sessionStorage.getItem(key) === id)
        sessionStorage.removeItem(key);
      await refetch();
    },
  });
  const open = (id?: string) => {
    initialized.current = true;
    setPanel(undefined);
    void connect("", undefined, id);
  };
  return {
    panel,
    show,
    close: () => setPanel(undefined),
    open,
    save,
    stop,
    settings,
    instances,
    available,
    active: instance,
    running: instances.filter((r) => r.status !== "saved").length,
  };
}

type Workspace = ReturnType<typeof useWorkspace>;

export function BrowserActions({ workspace: w }: { workspace: Workspace }) {
  return (
    <div className="rb-actions">
      <Tooltip title={t("浏览器设置")}>
        <Button
          type="text"
          aria-label={t("浏览器设置")}
          icon={<SettingOutlined />}
          onClick={() => w.show("settings")}
        />
      </Tooltip>
      <Tooltip title={t("管理与完全关闭浏览器")}>
        <Button
          type="text"
          aria-label={t("管理与完全关闭浏览器")}
          icon={<PoweroffOutlined />}
          onClick={() => w.show("instances")}
        >
          {w.running}
        </Button>
      </Tooltip>
    </div>
  );
}

export function BrowserTabs({ session }: { session: Session }) {
  const selected = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (session.activeTab)
      selected.current?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [session.activeTab]);
  return (
    <>
      <div className="rb-tabs" role="tablist" aria-label={t("浏览器标签页")}>
        {session.tabs.map((tab) => {
          const active = tab.id === session.activeTab;
          const label =
            tab.title && tab.title !== "about:blank"
              ? tab.title
              : tab.url || t("新标签页");
          return (
            <div className={active ? "rb-tab active" : "rb-tab"} key={tab.id}>
              <button
                ref={active ? selected : undefined}
                type="button"
                role="tab"
                aria-selected={active}
                title={label}
                onClick={() => session.send({ type: "select_tab", id: tab.id })}
              >
                <GlobalOutlined />
                <span>{label}</span>
              </button>
              <button
                type="button"
                aria-label={t("关闭标签页")}
                onClick={() => session.send({ type: "close_tab", id: tab.id })}
              >
                <CloseOutlined />
              </button>
            </div>
          );
        })}
      </div>
      <Button
        type="text"
        icon={<PlusOutlined />}
        aria-label={t("新建标签页")}
        title={t("新建标签页")}
        onClick={() => session.send({ type: "new_tab" })}
      />
    </>
  );
}

function Settings({
  workspace: w,
  settings,
}: { workspace: Workspace; settings: BrowserSettings }) {
  const [draft, set] = useState(settings);
  return (
    <div className="rb-options">
      <label htmlFor="rb-cdp">
        <span>
          {t("使用 CDP 远程浏览器")}
          <small>
            {draft.cdp
              ? t("支持无桌面服务器，网页可能识别到无头浏览器。")
              : t("保存后停止托管浏览器，通过 VNC 或 RDP 使用桌面浏览器。")}
          </small>
        </span>
        <Switch
          id="rb-cdp"
          checked={draft.cdp}
          onChange={(cdp) => set({ ...draft, cdp })}
        />
      </label>
      <label htmlFor="rb-restore">
        <span>
          {t("自动恢复上次浏览器")}
          <small>{t("重新进入时继续上次的标签页。")}</small>
        </span>
        <Switch
          id="rb-restore"
          disabled={!draft.cdp || draft.clear_on_disconnect}
          checked={draft.restore}
          onChange={(restore) => set({ ...draft, restore })}
        />
      </label>
      <label htmlFor="rb-clear">
        <span>
          {t("断开后清除浏览数据")}
          <small>{t("断开时删除当前实例的标签、Cookie 和网站数据。")}</small>
        </span>
        <Switch
          id="rb-clear"
          disabled={!draft.cdp}
          checked={draft.clear_on_disconnect}
          onChange={(clear) =>
            set({ ...draft, restore: !clear, clear_on_disconnect: clear })
          }
        />
      </label>
      <div className="rb-dialog-footer">
        <Button onClick={w.close}>{t("取消")}</Button>
        <Button
          type="primary"
          loading={w.save.isPending}
          onClick={() => w.save.mutate(draft)}
        >
          {t("保存")}
        </Button>
      </div>
    </div>
  );
}

function stateLabel(row: BrowserInstance) {
  switch (row.status) {
    case "saved":
      return t("已保存");
    case "starting":
      return t("启动中");
    case "closing":
      return t("正在关闭");
    case "detached":
      return t("已断开");
    default:
      return t("已连接");
  }
}

function Instances({ workspace: w }: { workspace: Workspace }) {
  const [confirm, set] = useState<string>();
  const canOpen = w.settings?.cdp && w.available;
  const finish = (id: string, erase: boolean) =>
    w.stop.mutate({ id, erase }, { onSuccess: () => set(undefined) });
  return (
    <>
      <div className="rb-instances-summary">
        <strong>{t("运行中 {0} 个", w.running)}</strong>
        <Button
          type="primary"
          aria-label={t("新建浏览器")}
          disabled={!canOpen}
          icon={<PlusOutlined />}
          onClick={() => w.open()}
        >
          {t("新建浏览器")}
        </Button>
      </div>
      <div className="rb-list">
        {!w.instances.length && <p>{t("暂无浏览器实例")}</p>}
        {w.instances.map((row) => (
          <div key={row.id} className="rb-instance">
            <div>
              <strong>
                {t("浏览器")} · {row.id.slice(0, 8)}
              </strong>
              <small>
                {row.id === w.active ? t("当前浏览器") : stateLabel(row)}{" "}
                {row.tabs > 0 && t(" · {0} 个标签页", row.tabs)} ·{" "}
                {new Date(row.last_active_at).toLocaleString()}
              </small>
            </div>
            {confirm === row.id && row.status !== "closing" ? (
              <div className="rb-confirm">
                <span>
                  {row.status === "saved" || w.settings?.clear_on_disconnect
                    ? t("将删除该实例的全部浏览数据，确认关闭？")
                    : t("关闭浏览器后是否保留登录状态和网站数据？")}
                </span>
                <Button
                  disabled={w.stop.isPending}
                  onClick={() => set(undefined)}
                >
                  {t("取消")}
                </Button>
                {row.status !== "saved" && !w.settings?.clear_on_disconnect && (
                  <Button
                    type="primary"
                    disabled={w.stop.isPending}
                    onClick={() => finish(row.id, false)}
                  >
                    {t("关闭并保留")}
                  </Button>
                )}
                <Button
                  danger
                  disabled={w.stop.isPending}
                  onClick={() => finish(row.id, true)}
                >
                  {t("关闭并清除")}
                </Button>
              </div>
            ) : (
              <div className="rb-instance-actions">
                {row.id !== w.active && row.status !== "closing" && (
                  <Button disabled={!canOpen} onClick={() => w.open(row.id)}>
                    {row.status === "connected" ? t("接管") : t("恢复")}
                  </Button>
                )}
                <Button
                  danger
                  disabled={row.status === "closing"}
                  onClick={() => set(row.id)}
                >
                  {row.status === "saved" ? t("清除数据") : t("完全关闭")}
                </Button>
              </div>
            )}
          </div>
        ))}
      </div>
    </>
  );
}

export function BrowserDialog({
  workspace: w,
  container,
}: { workspace: Workspace; container: HTMLElement | null }) {
  if (!w.panel) return null;
  return (
    <Modal
      open
      zIndex={1300}
      getContainer={container ?? false}
      title={
        w.panel === "settings" ? t("浏览器设置") : t("管理与完全关闭浏览器")
      }
      footer={null}
      onCancel={w.close}
    >
      {!w.settings ? (
        <Spin />
      ) : w.panel === "settings" ? (
        <Settings workspace={w} settings={w.settings} />
      ) : (
        <Instances workspace={w} />
      )}
    </Modal>
  );
}

export function DesktopAccess() {
  const vnc = useAuthStore((state) => state.hasPermission("system:vnc:list"));
  const rdp = useAuthStore((state) => state.hasPermission("system:rdp:list"));
  return (
    <div>
      <p>{t("CDP 已关闭。连接远程桌面后，在桌面中打开浏览器。")}</p>
      <div className="rb-desktop">
        {vnc && (
          <Link to="/admin/system/vnc">
            <Button type="primary">VNC</Button>
          </Link>
        )}
        {rdp && (
          <Link to="/admin/system/rdp">
            <Button type="primary">RDP</Button>
          </Link>
        )}
        {!vnc && <span hidden={rdp}>{t("当前账号没有远程桌面权限")}</span>}
      </div>
    </div>
  );
}

import {
  ApiOutlined,
  CloseOutlined,
  GlobalOutlined,
  PlusOutlined,
  PoweroffOutlined,
  SettingOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Button, Input, Modal, Segmented, Spin, Switch, Tooltip } from "antd";
import { useEffect, useRef, useState } from "react";
import {
  type BrowserInstance,
  type BrowserSettings,
  type BrowserStatus,
  closeBrowser,
  diagnoseNetwork,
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
  host: BrowserStatus | undefined,
  refreshInstall: () => Promise<BrowserStatus>,
) {
  const owner = useAuthStore((state) => state.user?.pid);
  const [panel, setPanel] = useState<"settings" | "instances" | "network">();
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
  const needsDisplay =
    !!settings && !settings.cdp && host?.display_ready === false;
  const available = !!host?.available && !needsDisplay;
  const installable =
    !!host &&
    !host.installing &&
    ((!host.available && !!host.install_package) ||
      (host.available && needsDisplay && host.can_install_display));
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
  function show(kind: "settings" | "instances" | "network") {
    setPanel(kind);
    void refetch();
  }
  const save = useMutation({
    mutationFn: saveBrowserSettings,
    onSuccess: async (result) => {
      if (
        (settings?.cdp !== result.cdp || settings?.proxy !== result.proxy) &&
        phase !== "idle"
      )
        disconnect();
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
    void connect("", installable ? refreshInstall : undefined, id, true);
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
    available: available || installable,
    installable,
    needsDisplay,
    platform: host?.platform,
    active: instance,
    running: instances.filter((r) => r.status !== "saved").length,
  };
}

type Workspace = ReturnType<typeof useWorkspace>;

export function BrowserActions({ workspace: w }: { workspace: Workspace }) {
  return (
    <div className="rb-actions">
      <Tooltip title={t("网络诊断")}>
        <Button
          type="text"
          aria-label={t("网络诊断")}
          icon={<ApiOutlined />}
          onClick={() => w.show("network")}
        />
      </Tooltip>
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
  const proxy = draft.proxy?.trim() || null;
  const restart =
    !!w.running && (settings.cdp !== draft.cdp || settings.proxy !== proxy);
  return (
    <div className="rb-options">
      <section className="rb-mode">
        <strong>{t("浏览器模式")}</strong>
        <Segmented
          block
          options={[
            { label: t("普通图形浏览器"), value: "graphical" },
            { label: t("无头 CDP"), value: "cdp" },
          ]}
          value={draft.cdp ? "cdp" : "graphical"}
          onChange={(mode) => set({ ...draft, cdp: mode === "cdp" })}
        />
        <small>
          {draft.cdp
            ? t("后台运行，仅传输网页内容。")
            : w.platform === "linux"
              ? t("在独立虚拟屏幕上使用原生窗口和标签页。")
              : w.platform === "macos"
                ? t(
                    "需要 macOS 14 及以上，授予屏幕录制和辅助功能权限。仅传输浏览器窗口。",
                  )
                : t(
                    "需要已登录的交互式桌面。请保持浏览器窗口打开，不要最小化。",
                  )}
        </small>
      </section>
      <section className="rb-mode">
        <strong>{t("独立代理")}</strong>
        <Input
          allowClear
          autoComplete="off"
          placeholder="http://127.0.0.1:7890"
          aria-label={t("独立代理")}
          value={draft.proxy ?? ""}
          maxLength={320}
          onChange={(event) =>
            set({ ...draft, proxy: event.target.value || null })
          }
        />
        <small>
          {t("留空直连。支持 HTTP、HTTPS、SOCKS5，请勿填写账号和密码。")}
        </small>
      </section>
      <label htmlFor="rb-restore">
        <span>
          {t("自动恢复上次浏览器")}
          <small>{t("重新进入时继续上次的标签页。")}</small>
        </span>
        <Switch
          id="rb-restore"
          disabled={draft.clear_on_disconnect}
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
          checked={draft.clear_on_disconnect}
          onChange={(clear) =>
            set({ ...draft, restore: !clear, clear_on_disconnect: clear })
          }
        />
      </label>
      {restart && (
        <div className="rb-change">
          {t("保存将关闭你正在运行的浏览器，断开清除规则仍然生效。")}
        </div>
      )}
      <div className="rb-dialog-footer">
        <Button onClick={w.close}>{t("取消")}</Button>
        <Button
          type="primary"
          loading={w.save.isPending}
          onClick={() => w.save.mutate({ ...draft, proxy })}
        >
          {restart ? t("保存并关闭实例") : t("保存")}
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
  const canOpen = w.available;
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
          {w.installable ? t("安装并新建") : t("新建浏览器")}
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
        w.panel === "settings"
          ? t("浏览器设置")
          : w.panel === "network"
            ? t("网络诊断")
            : t("管理与完全关闭浏览器")
      }
      footer={null}
      onCancel={w.close}
    >
      {!w.settings ? (
        <Spin />
      ) : w.panel === "settings" ? (
        <Settings workspace={w} settings={w.settings} />
      ) : w.panel === "network" ? (
        <NetworkPanel settings={w.settings} />
      ) : (
        <Instances workspace={w} />
      )}
    </Modal>
  );
}

function NetworkPanel({ settings }: { settings: BrowserSettings }) {
  const { mutate, isPending, data, isError } = useMutation({
    mutationFn: diagnoseNetwork,
    retry: false,
  });
  const labels = {
    http: t("已响应"),
    dns: t("域名解析失败"),
    tls: t("TLS 证书异常"),
    proxy: t("代理连接失败"),
    timeout: t("连接超时"),
    connect: t("连接失败"),
  };
  return (
    <div className="rb-network">
      <div className="rb-network-head">
        <div>
          <strong>{settings.proxy ? t("独立代理") : t("服务器直连")}</strong>
          {settings.proxy && <small>{settings.proxy}</small>}
        </div>
        <Button type="primary" loading={isPending} onClick={() => mutate()}>
          {data ? t("重新检测") : t("开始检测")}
        </Button>
      </div>
      <div aria-live="polite">
        {isPending ? (
          <div className="rb-testing">
            <Spin size="small" />
            {t("正在检测网络")}
          </div>
        ) : isError ? (
          <p>{t("检测失败，请重试")}</p>
        ) : (
          data?.checks.map((check) => (
            <div key={check.host} className="rb-check">
              <span>{check.host}</span>
              <strong
                className={
                  !check.http_status
                    ? "rb-bad"
                    : check.http_status >= 400
                      ? "rb-warn"
                      : "rb-ok"
                }
              >
                {check.http_status
                  ? `HTTP ${check.http_status}`
                  : labels[check.result]}
              </strong>
              <span>{check.elapsed_ms} ms</span>
            </div>
          ))
        )}
      </div>
      <small>
        {t(
          "使用已保存的网络配置检测 HTTPS 响应，不携带登录信息。收到响应仅代表站点可达。",
        )}
      </small>
    </div>
  );
}

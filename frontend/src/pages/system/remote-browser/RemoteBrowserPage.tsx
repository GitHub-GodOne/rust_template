import {
  ArrowLeftOutlined,
  ArrowRightOutlined,
  CloseOutlined,
  DesktopOutlined,
  DisconnectOutlined,
  EditOutlined,
  FullscreenExitOutlined,
  FullscreenOutlined,
  GlobalOutlined,
  LoadingOutlined,
  LockOutlined,
  ReloadOutlined,
  SendOutlined,
} from "@ant-design/icons";
import { useQuery } from "@tanstack/react-query";
import { Alert, Button, Spin, Tooltip } from "antd";
import { type ReactNode, useEffect, useRef } from "react";
import { getBrowserStatus } from "../../../api/admin/remoteBrowser";
import { t } from "../../../i18n";
import { WorkspaceHome } from "../../../layouts/WorkspaceHome";
import { useAuthStore } from "../../../stores/auth";
import { useRemoteFullscreen } from "../remote-desktop/RemoteFullscreen";
import { TrackpadCursor } from "../vnc/VncQuickBar";
import {
  BrowserActions,
  BrowserDialog,
  BrowserTabs,
  useWorkspace,
} from "./BrowserControls";
import { useBrowserPointer } from "./BrowserPointer";
import { useBrowserSession } from "./useBrowserSession";
import { normalizeAddress } from "./viewer";
import "./browser.css";

function Tool({
  name,
  icon,
  run,
  disabled = false,
  danger = false,
}: {
  name: string;
  icon: ReactNode;
  run: () => void;
  disabled?: boolean;
  danger?: boolean;
}) {
  return (
    <Tooltip title={name} mouseEnterDelay={0.5}>
      <Button
        type="text"
        aria-label={name}
        icon={icon}
        danger={danger}
        disabled={disabled}
        onMouseDown={(event) => event.preventDefault()}
        onClick={run}
      />
    </Tooltip>
  );
}

export default function RemoteBrowserPage({ visible }: { visible: boolean }) {
  const canConnect = useAuthStore((state) =>
    state.hasPermission("system:remote_browser:connect"),
  );
  const session = useBrowserSession(visible, canConnect);
  const { phase, send, keyboard, canvas, notice, history, loading } = session;
  const root = useRef<HTMLElement>(null);
  const pointer = useBrowserPointer(session, visible, root);
  const live = phase === "connected";
  const starting = phase === "connecting";
  useEffect(() => {
    if (!visible || !live) return;
    document.body.classList.add("rb-viewer-open");
    return () => document.body.classList.remove("rb-viewer-open");
  }, [visible, live]);
  const status = useQuery({
    queryKey: ["remote-browser-status"],
    queryFn: getBrowserStatus,
    enabled: visible,
    staleTime: 10000,
    refetchInterval: (query) =>
      visible && !starting && query.state.data?.installing ? 2500 : false,
  });
  const host = status.data;
  const refreshInstall = async () => {
    const result = await status.refetch({ throwOnError: true });
    if (!result.data) throw new Error("Missing browser status");
    return result.data;
  };
  const workspace = useWorkspace(
    session,
    visible,
    canConnect,
    host,
    refreshInstall,
  );
  const missingDisplay = workspace.needsDisplay;
  const setup = !live && workspace.installable;
  const installing = !live && (host?.installing || (starting && setup));
  const blocked =
    !canConnect || !workspace.settings || (!live && !workspace.available);
  const platform =
    host?.platform === "windows"
      ? "Windows"
      : host?.platform === "macos"
        ? "macOS"
        : host?.platform === "linux"
          ? "Linux"
          : host?.platform;
  const { full, toggle } = useRemoteFullscreen(visible && live, root);

  useEffect(() => {
    if (!visible) return;
    const node = root.current;
    const viewport = window.visualViewport;
    function measure() {
      if (!node) return;
      const height = viewport?.height ?? window.innerHeight;
      const top = viewport?.offsetTop ?? 0;
      node.style.setProperty("--rb-height", `${height}px`);
      node.style.setProperty("--rb-top", `${top}px`);
      node.style.setProperty(
        "--rb-fit",
        `${Math.max(300, height - node.getBoundingClientRect().top - 22)}px`,
      );
    }
    measure();
    const observer = new ResizeObserver(measure);
    if (node?.parentElement) observer.observe(node.parentElement);
    window.addEventListener("resize", measure);
    viewport?.addEventListener("resize", measure);
    viewport?.addEventListener("scroll", measure);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", measure);
      viewport?.removeEventListener("resize", measure);
      viewport?.removeEventListener("scroll", measure);
    };
  }, [visible]);

  const address = (
    <form
      className="rb-address"
      onSubmit={(event) => {
        event.preventDefault();
        if (blocked || starting || installing) return;
        if (setup && !session.address.trim()) {
          void session.navigate("", refreshInstall);
          return;
        }
        const target = normalizeAddress(session.address);
        if (!target) {
          session.setNotice(t("仅支持 HTTP 或 HTTPS 网址"));
          return;
        }
        (
          event.currentTarget.elements.namedItem("address") as HTMLInputElement
        ).blur();
        void session.navigate(target, setup ? refreshInstall : undefined);
      }}
    >
      {loading ? (
        <LoadingOutlined />
      ) : live && session.secure && session.address === session.url.current ? (
        <LockOutlined />
      ) : (
        <GlobalOutlined />
      )}
      <input
        name="address"
        type="text"
        aria-label={t("网址")}
        placeholder={t("输入网址并按回车")}
        autoComplete="off"
        inputMode="url"
        autoCapitalize="none"
        spellCheck={false}
        maxLength={8192}
        disabled={blocked || starting || installing}
        value={session.address}
        onChange={(e) => session.setAddress(e.target.value)}
        onFocus={(e) => {
          session.editing.current = true;
          e.target.select();
        }}
        onBlur={() => {
          session.editing.current = false;
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            session.setAddress(session.url.current);
            e.currentTarget.blur();
          }
        }}
      />
      <Button
        aria-label={setup ? undefined : live ? t("访问") : t("启动浏览器")}
        htmlType="submit"
        disabled={blocked || installing}
        type={live ? "text" : "primary"}
        icon={
          setup ? undefined : live ? <SendOutlined /> : <ArrowRightOutlined />
        }
        loading={starting || installing}
      >
        {setup
          ? session.address.trim()
            ? t("安装并访问")
            : t("自动安装")
          : null}
      </Button>
    </form>
  );

  const banner = notice && (
    <div className="rb-notice" aria-live="polite">
      {notice}
      <Tool
        name={t("关闭")}
        icon={<CloseOutlined />}
        run={() => session.setNotice("")}
      />
    </div>
  );
  return (
    <section
      ref={root}
      aria-label={t("远程浏览器")}
      className={[
        "remote-browser",
        live ? "rb-live" : "",
        full ? "rb-full" : "",
      ].join(" ")}
    >
      {canConnect && (
        <div className={live ? "rb-strip" : "rb-strip rb-strip-idle"}>
          {live && <WorkspaceHome mobileOnly />}
          {live && !session.graphical && <BrowserTabs session={session} />}
          {live && session.graphical && pointer.controls}
          {live && session.graphical && (
            <>
              <Tool
                name={pointer.open ? t("关闭键盘") : t("键盘")}
                icon={<EditOutlined />}
                run={pointer.toggleKeyboard}
              />
              <Tool
                name={full ? t("退出全屏") : t("全屏")}
                icon={
                  full ? <FullscreenExitOutlined /> : <FullscreenOutlined />
                }
                run={toggle}
              />
              <Tool
                name={t("断开连接")}
                icon={<DisconnectOutlined />}
                danger
                run={() => session.disconnect()}
              />
            </>
          )}
          <BrowserActions workspace={workspace} />
        </div>
      )}
      <BrowserDialog workspace={workspace} container={root.current} />
      {live ? (
        !session.graphical && (
          <div
            className="rb-tools"
            role="toolbar"
            aria-label={t("浏览器工具栏")}
          >
            <Tool
              name={t("后退")}
              icon={<ArrowLeftOutlined />}
              disabled={!history.back}
              run={() => send({ type: "back" })}
            />
            <Tool
              name={t("前进")}
              icon={<ArrowRightOutlined />}
              disabled={!history.forward}
              run={() => send({ type: "forward" })}
            />
            <Tool
              name={loading ? t("停止加载") : t("刷新")}
              icon={loading ? <CloseOutlined /> : <ReloadOutlined />}
              run={() => send({ type: loading ? "stop" : "reload" })}
            />
            {address}
            {pointer.controls}
            <Tool
              name={pointer.open ? t("关闭键盘") : t("键盘")}
              icon={<EditOutlined />}
              run={pointer.toggleKeyboard}
            />
            <Tool
              name={full ? t("退出全屏") : t("全屏")}
              icon={full ? <FullscreenExitOutlined /> : <FullscreenOutlined />}
              run={toggle}
            />
            <Tool
              name={t("断开连接")}
              icon={<DisconnectOutlined />}
              danger
              run={() => session.disconnect()}
            />
          </div>
        )
      ) : (
        <div className="rb-start">
          <div className="rb-welcome">
            <div className="rb-emblem">
              <GlobalOutlined />
            </div>
            <h1>{t("远程浏览器")}</h1>
            {status.isLoading ||
            (canConnect && !workspace.settings && !status.isError) ? (
              <Spin />
            ) : (
              <div className="rb-server">
                <DesktopOutlined /> {platform}
                {host?.architecture && !host.available
                  ? ` · ${host.architecture}`
                  : ""}
                {host?.browser ? ` · ${host.browser}` : ""}
                {workspace.settings && (
                  <span>
                    {" "}
                    ·{" "}
                    {workspace.settings.cdp
                      ? t("无头 CDP")
                      : t("普通图形浏览器")}
                  </span>
                )}
              </div>
            )}
            {!status.isLoading &&
              (workspace.settings || !canConnect || status.isError) &&
              (installing ? (
                <output className="rb-connecting">
                  <Spin size="small" />
                  {missingDisplay
                    ? t("正在安装图形组件，请稍候")
                    : t("正在安装浏览器，可稍后返回此页面")}
                </output>
              ) : blocked ? (
                <Alert
                  showIcon
                  type="warning"
                  message={
                    !canConnect
                      ? t("当前账号没有使用远程浏览器的权限")
                      : status.isError
                        ? t("加载失败")
                        : missingDisplay && host?.available
                          ? t(
                              "请联系管理员安装图形组件，或在设置中选择无头 CDP。",
                            )
                          : host?.reason === "invalid_path"
                            ? t(
                                "指定的 REMOTE_BROWSER_BIN 路径不可用，请检查文件及执行权限。",
                              )
                            : t(
                                "请在服务器安装 Chrome、Chromium 或 Edge，也可通过 REMOTE_BROWSER_BIN 指定浏览器路径。",
                              )
                  }
                  action={
                    <Button
                      onClick={() => void status.refetch()}
                      loading={status.isFetching}
                    >
                      {t("重新检测")}
                    </Button>
                  }
                />
              ) : (
                address
              ))}
            {setup && !installing && canConnect && (
              <>
                <p>
                  {t("将在服务器安装")}{" "}
                  {[
                    host?.install_package,
                    missingDisplay && "Xvfb · x11vnc · xdotool",
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </p>
                {host?.install_error && (
                  <Alert showIcon type="error" message={host.install_error} />
                )}
              </>
            )}
            {starting && !installing ? (
              <div className="rb-connecting">
                <Spin size="small" />
                {t("正在启动浏览器")}
                <Button type="link" onClick={() => session.disconnect()}>
                  {t("取消")}
                </Button>
              </div>
            ) : (
              !blocked &&
              !setup &&
              !installing && (
                <>
                  <p>
                    {workspace.settings?.clear_on_disconnect
                      ? t("使用服务器网络访问网页，断开后清除本次浏览数据。")
                      : t("断开后保留浏览数据，可从浏览器列表继续访问。")}
                  </p>
                  {!!workspace.instances.length && (
                    <Button onClick={() => workspace.show("instances")}>
                      {t("查看我的浏览器")}
                    </Button>
                  )}
                </>
              )
            )}
            {banner}
          </div>
        </div>
      )}
      <div
        ref={pointer.stageRef}
        className={`rb-stage${pointer.trackpad ? " is-trackpad" : ""}`}
        hidden={!live}
      >
        <div
          ref={session.display}
          className="rb-graphical"
          hidden={!session.nativeDisplay}
        />
        <canvas
          hidden={session.nativeDisplay}
          ref={canvas}
          aria-label={t("远程网页")}
          width={1280}
          height={800}
        />
        <TrackpadCursor ref={pointer.cursorRef} />
        <textarea
          inputMode="text"
          className="rb-keyboard"
          ref={keyboard}
          tabIndex={-1}
          aria-label={t("远程键盘输入")}
          autoComplete="off"
          autoCapitalize="none"
          autoCorrect="off"
          rows={1}
          spellCheck={false}
        />
        {live && banner}
      </div>
    </section>
  );
}

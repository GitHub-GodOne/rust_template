import { ConfigProvider, Grid, Layout, Spin, theme } from "antd";
import { type CSSProperties, Suspense, lazy, useEffect, useState } from "react";
import { Outlet, useLocation } from "react-router-dom";
import { useAuthStore } from "../stores/auth";
import { useRemoteAudioStore } from "../stores/remoteAudio";
import { useUiStore } from "../stores/ui";
import { AdminDock } from "./AdminDock";
import { AdminTabs } from "./AdminTabs";
import { HeaderBar } from "./HeaderBar";
import { MenuCommandPalette } from "./MenuCommandPalette";
import { Sidebar } from "./Sidebar";
import { ShortcutProvider, useShortcut } from "./shortcuts/ShortcutProvider";
import { useRealtimeEvents } from "./useRealtimeEvents";
import "./content-fill.css";

const RemoteBrowserPage = lazy(
  () => import("../pages/system/remote-browser/RemoteBrowserPage"),
);
const RdpPage = lazy(() =>
  import("../pages/system/rdp/RdpPage").then((m) => ({ default: m.RdpPage })),
);
const SshPage = lazy(() =>
  import("../pages/system/ssh/SshPage").then((m) => ({ default: m.SshPage })),
);
const VncPage = lazy(() =>
  import("../pages/system/vnc/VncPage").then((m) => ({ default: m.VncPage })),
);

const loading = (
  <div className="route-loading">
    <Spin />
  </div>
);
const { Content } = Layout;

export function AdminLayout() {
  const user = useAuthStore((state) => state.user?.pid);
  return (
    <ShortcutProvider key={user} user={user}>
      <AdminWorkspace />
    </ShortcutProvider>
  );
}

function AdminWorkspace() {
  useRealtimeEvents();
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const [menuSearchOpen, setMenuSearchOpen] = useState(false);
  const [sshPageMounted, setSshPageMounted] = useState(false);
  const [vncPageMounted, setVncPageMounted] = useState(false);
  const [rdpPageMounted, setRdpPageMounted] = useState(false);
  const [browserMounted, setBrowserMounted] = useState(false);
  const hasBrowserPermission = useAuthStore((state) =>
    state.hasPermission("system:remote_browser:list"),
  );
  const hasRdpPermission = useAuthStore((state) =>
    state.hasPermission("system:rdp:list"),
  );
  const location = useLocation();
  const hasSshPermission = useAuthStore((state) =>
    state.hasPermission("system:ssh:list"),
  );
  const hasVncPermission = useAuthStore((state) =>
    state.hasPermission("system:vnc:list"),
  );
  const contentZoom = useUiStore((state) => state.contentZoom);
  const collapsed = useUiStore((state) => state.sidebarCollapsed);
  const dockVisible = useUiStore((state) => state.dockVisible);
  const toggleSidebarCollapsed = useUiStore(
    (state) => state.toggleSidebarCollapsed,
  );
  const screens = Grid.useBreakpoint();
  const isMobile = !screens.md;
  const toggleMenu = () => {
    if (isMobile) setMobileMenuOpen((current) => !current);
    else toggleSidebarCollapsed();
  };
  useShortcut("search", () => setMenuSearchOpen(true));
  useShortcut("sidebar", toggleMenu);
  const effectiveContentZoom = contentZoom;
  const densityLevel = Math.round((effectiveContentZoom - 0.7) * 10);
  const densityFontSize = 11 + densityLevel;
  const densityControlHeight = 28 + Math.round((densityLevel * 8) / 3);
  const densityStyle = {
    "--admin-density-font-size": `${densityFontSize}px`,
    "--admin-density-table-font-size": `${densityFontSize}px`,
    "--admin-density-table-head-y": `${6 + densityLevel}px`,
    "--admin-density-table-cell-y": `${5 + densityLevel}px`,
    "--admin-density-table-x": `${7 + densityLevel}px`,
    "--admin-density-page-title": `${19 + densityLevel * 2}px`,
    "--admin-density-page-icon": `${32 + densityLevel * 2}px`,
  } as CSSProperties;
  const isSshPage = location.pathname === "/admin/system/ssh";
  const isVncPage = location.pathname === "/admin/system/vnc";
  const isRdpPage = location.pathname === "/admin/system/rdp";
  const isChatPage =
    location.pathname.replace(/\/$/, "") === "/admin/system/im";
  const isBrowserPage = location.pathname === "/admin/system/remote-browser";
  const isKeepAlivePage = isBrowserPage || isSshPage || isVncPage || isRdpPage;
  const {
    token: { borderRadiusLG },
  } = theme.useToken();

  useEffect(() => {
    if (isRdpPage && hasRdpPermission) setRdpPageMounted(true);
  }, [isRdpPage, hasRdpPermission]);

  useEffect(() => {
    if (isBrowserPage && hasBrowserPermission) setBrowserMounted(true);
  }, [isBrowserPage, hasBrowserPermission]);

  // 远程音频 plays across pages, but not past signing out.
  useEffect(() => () => useRemoteAudioStore.getState().stop(), []);

  useEffect(() => {
    if (isSshPage && hasSshPermission) {
      setSshPageMounted(true);
    }
    if (isVncPage && hasVncPermission) {
      setVncPageMounted(true);
    }
  }, [hasSshPermission, hasVncPermission, isSshPage, isVncPage]);

  return (
    <Layout
      className={`admin-root${isChatPage ? " admin-chat-open" : ""}${dockVisible ? " admin-dock-visible" : ""}`}
    >
      <Sidebar
        collapsed={collapsed}
        isMobile={isMobile}
        open={mobileMenuOpen}
        onClose={() => setMobileMenuOpen(false)}
        onToggleCollapsed={toggleSidebarCollapsed}
      />
      <Layout className="admin-main-layout">
        <HeaderBar
          collapsed={isMobile ? true : collapsed}
          onToggle={toggleMenu}
          onOpenMenuSearch={() => setMenuSearchOpen(true)}
        />
        <AdminTabs />
        <Content className="admin-content-shell">
          <div className="admin-content-frame">
            <ConfigProvider
              theme={{
                token: {
                  controlHeight: densityControlHeight,
                  fontSize: densityFontSize,
                },
              }}
            >
              <div className="admin-content-density" style={densityStyle}>
                <div
                  className={`admin-content${isKeepAlivePage ? " admin-content-immersive" : ""}`}
                  style={{ borderRadius: isMobile ? 0 : borderRadiusLG }}
                >
                  <div hidden={isKeepAlivePage}>
                    <Suspense fallback={loading}>
                      <Outlet />
                    </Suspense>
                  </div>
                  {sshPageMounted && hasSshPermission ? (
                    <div hidden={!isSshPage}>
                      <Suspense fallback={loading}>
                        <SshPage visible={isSshPage} />
                      </Suspense>
                    </div>
                  ) : null}
                  {vncPageMounted && hasVncPermission ? (
                    <div hidden={!isVncPage}>
                      <Suspense fallback={loading}>
                        <VncPage visible={isVncPage} />
                      </Suspense>
                    </div>
                  ) : null}
                  {browserMounted && hasBrowserPermission ? (
                    <div hidden={!isBrowserPage}>
                      <Suspense fallback={loading}>
                        <RemoteBrowserPage visible={isBrowserPage} />
                      </Suspense>
                    </div>
                  ) : null}
                  {rdpPageMounted && hasRdpPermission ? (
                    <div hidden={!isRdpPage}>
                      <Suspense fallback={loading}>
                        <RdpPage visible={isRdpPage} />
                      </Suspense>
                    </div>
                  ) : null}
                </div>
              </div>
            </ConfigProvider>
          </div>
        </Content>
      </Layout>
      <MenuCommandPalette
        open={menuSearchOpen}
        onOpenChange={setMenuSearchOpen}
      />
      <AdminDock />
    </Layout>
  );
}

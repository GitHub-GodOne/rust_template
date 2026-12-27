import {
  BranchesOutlined,
  FontSizeOutlined,
  HomeOutlined,
  LogoutOutlined,
  MenuFoldOutlined,
  MenuUnfoldOutlined,
  SettingOutlined,
  UserOutlined,
  ZoomInOutlined,
  ZoomOutOutlined,
} from "@ant-design/icons";
import { Button, Layout, Space, Tooltip, Typography, message } from "antd";
import type { MenuProps } from "antd";
import { Fragment, useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { current, logout, switchCurrentDepartment } from "../api/auth";
import {
  defaultAdminMenus,
  mergeMenuItems,
  standalonePageTitle,
} from "../app/menu";
import { t } from "../i18n";
import { useAuthStore } from "../stores/auth";
import { useUiStore } from "../stores/ui";
import { reportError } from "../utils/diagnostics";
import { HeaderActions } from "./HeaderActions";
import { findMenuTrail, menuLabel } from "./menuTrail";
import {
  useOpenShortcutSettings,
  useShortcut,
} from "./shortcuts/ShortcutProvider";

const { Header } = Layout;

export function HeaderBar({
  mobile,
  openTabs,
  collapsed,
  onToggle,
  onOpenMenuSearch,
}: {
  mobile: boolean;
  openTabs: () => void;
  collapsed: boolean;
  onToggle: () => void;
  onOpenMenuSearch: () => void;
}) {
  const user = useAuthStore((state) => state.user);
  const tenant = useAuthStore((state) => state.tenant);
  const departments = useAuthStore((state) => state.departments);
  const currentDepartment = useAuthStore((state) => state.currentDepartment);
  const signOut = useAuthStore((state) => state.signOut);
  const setSession = useAuthStore((state) => state.setSession);
  const contentZoom = useUiStore((state) => state.contentZoom);
  const zoomIn = useUiStore((state) => state.zoomIn);
  const zoomOut = useUiStore((state) => state.zoomOut);
  const resetZoom = useUiStore((state) => state.resetZoom);
  const openShortcuts = useOpenShortcutSettings();
  useShortcut("zoomIn", zoomIn, contentZoom < 1);
  useShortcut("zoomOut", zoomOut, contentZoom > 0.7);
  useShortcut("zoomReset", resetZoom);
  const [switchingDepartment, setSwitchingDepartment] = useState(false);
  const navigate = useNavigate();
  const { pathname } = useLocation();

  const showDepartmentSwitch =
    Boolean(tenant?.departments_enabled) && departments.length > 1;

  const handleDepartmentChange = async (departmentId?: number) => {
    setSwitchingDepartment(true);
    try {
      await switchCurrentDepartment(departmentId ?? null);
      const session = await current();
      setSession({
        user: {
          pid: session.pid,
          name: session.name,
          email: session.email,
        },
        roles: session.roles,
        permissions: session.permissions,
        menus: session.menus,
        desktopCatalog: session.desktop_catalog,
        tenant: session.tenant ?? null,
        departments: session.departments,
        currentDepartment: session.current_department ?? null,
        dataScopes: session.data_scopes,
        effectiveDataScope: session.effective_data_scope,
      });
      message.success(t("当前部门已切换"));
    } catch (error) {
      reportError(t("部门切换失败"), error);
    } finally {
      setSwitchingDepartment(false);
    }
  };

  const menuItems: MenuProps["items"] = [
    {
      key: "keyboard-shortcuts",
      label: t("快捷键设置"),
      icon: <SettingOutlined />,
      onClick: openShortcuts,
    },
    {
      key: "profile",
      icon: <UserOutlined />,
      label: t("个人中心"),
      onClick: () => navigate("/admin/profile"),
    },
    {
      key: "settings",
      icon: <SettingOutlined />,
      label: t("系统设置"),
      onClick: () => navigate("/admin/system/settings"),
    },
    {
      type: "group" as const,
      label: t("页面缩放"),
      children: [
        {
          key: "zoom-out",
          icon: <ZoomOutOutlined />,
          label: t("缩小页面"),
          disabled: contentZoom <= 0.7,
          onClick: zoomOut,
        },
        {
          key: "zoom-reset",
          icon: <FontSizeOutlined />,
          label: `${t("重置页面缩放")}（${Math.round(contentZoom * 100)}%）`,
          onClick: resetZoom,
        },
        {
          key: "zoom-in",
          icon: <ZoomInOutlined />,
          label: t("放大页面"),
          disabled: contentZoom >= 1,
          onClick: zoomIn,
        },
      ],
    },
    ...(showDepartmentSwitch
      ? [
          {
            type: "group" as const,
            label: t("切换部门"),
            children: departments.map((department) => ({
              key: `department-${department.id}`,
              icon: <BranchesOutlined />,
              label:
                department.id === currentDepartment?.id
                  ? t("{0}（当前）", department.name)
                  : department.name,
              disabled:
                switchingDepartment || department.id === currentDepartment?.id,
              onClick: () => handleDepartmentChange(department.id),
            })),
          },
        ]
      : []),
    {
      type: "divider",
    },
    {
      key: "logout",
      icon: <LogoutOutlined />,
      label: t("退出登录"),
      onClick: async () => {
        await logout();
        signOut();
        navigate("/login", { replace: true });
      },
    },
  ];

  return (
    <Header className="admin-header">
      <Space size={12} className="admin-header-leading">
        <Tooltip title={collapsed ? t("展开导航") : t("收起导航")}>
          <Button
            type="text"
            className="admin-icon-button"
            aria-label={collapsed ? t("展开导航") : t("收起导航")}
            icon={collapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />}
            onClick={onToggle}
          />
        </Tooltip>
        {pathname !== "/admin/dashboard" && (
          <button
            type="button"
            className="admin-mobile-home"
            aria-label={t("返回首页")}
            title={t("返回首页")}
            onClick={() => navigate("/admin/dashboard")}
          >
            <HomeOutlined />
          </button>
        )}
        <PageTrail />
      </Space>
      <HeaderActions
        key={user?.pid}
        mobile={mobile}
        openTabs={openTabs}
        accountId={user?.pid}
        name={user?.name}
        menuItems={menuItems}
        search={onOpenMenuSearch}
      />
    </Header>
  );
}

/** Where the current page sits in the menu, e.g. 系统管理 / 素材库. */
function PageTrail() {
  const menus = useAuthStore((state) => state.menus);
  const { pathname } = useLocation();
  const trail = useMemo(() => {
    const items =
      menus.length > 0
        ? mergeMenuItems(menus, defaultAdminMenus)
        : defaultAdminMenus;
    return findMenuTrail(pathname, items);
  }, [menus, pathname]);

  if (trail.length === 0) {
    return (
      <div className="admin-header-title-wrap">
        <Typography.Text strong className="admin-header-title">
          {standalonePageTitle(pathname) ?? t("后台管理")}
        </Typography.Text>
      </div>
    );
  }
  return (
    <nav className="admin-page-trail" aria-label={t("当前位置")}>
      {trail.map((item, index) => {
        const last = index === trail.length - 1;
        return (
          <Fragment key={item.key}>
            {index > 0 ? (
              <span className="admin-page-trail-sep" aria-hidden="true">
                /
              </span>
            ) : null}
            <span
              className={
                last ? "admin-page-trail-current" : "admin-page-trail-parent"
              }
              aria-current={last ? "page" : undefined}
            >
              {menuLabel(item)}
            </span>
          </Fragment>
        );
      })}
    </nav>
  );
}

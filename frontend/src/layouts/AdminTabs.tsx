import { CloseOutlined } from "@ant-design/icons";
import { useQueryClient } from "@tanstack/react-query";
import { Button, Drawer, Tabs } from "antd";
import { useEffect, useMemo, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import {
  defaultAdminMenus,
  findMenuByPath,
  mergeMenuItems,
  standalonePageTitle,
} from "../app/menu";
import { t, tData } from "../i18n";
import { useAuthStore } from "../stores/auth";

import { transactionLabel } from "../app/transactionCode";

const homePath = "/admin/dashboard";

function normalizeAdminPath(pathname: string) {
  return pathname === "/admin" ? homePath : pathname;
}

function fallbackLabel(pathname: string) {
  return (
    standalonePageTitle(pathname) ??
    pathname.split("/").filter(Boolean).at(-1)?.replaceAll("-", " ") ??
    t("页面")
  );
}

export function AdminTabs({
  open,
  close,
}: { open: boolean; close: () => void }) {
  const cache = useQueryClient();
  const user = useAuthStore((state) => state.user?.pid);
  const codes = useAuthStore((state) => state.transactionCodes);
  const menus = useAuthStore((state) => state.menus);
  const location = useLocation();
  const navigate = useNavigate();
  const visibleMenus = useMemo(
    () =>
      menus.length > 0
        ? mergeMenuItems(menus, defaultAdminMenus)
        : defaultAdminMenus,
    [menus],
  );
  const [tabs, setTabs] = useState<string[]>([homePath]);
  const tabUrls = useRef(new Map<string, string>());
  const activePath = normalizeAdminPath(location.pathname);

  useEffect(() => {
    if (!activePath.startsWith("/admin")) {
      return;
    }

    tabUrls.current.set(
      activePath,
      activePath + location.search + location.hash,
    );
    setTabs((current) => {
      const closed = location.state?.closedTab;
      const next =
        closed && current.includes(closed)
          ? current.filter((path) => path !== closed)
          : current;
      return next.includes(activePath) ? next : [...next, activePath];
    });
  }, [activePath, location.state, location.search, location.hash]);

  const closeTab = (targetKey: string) => {
    if (targetKey === homePath) {
      return;
    }

    if (targetKey === "/admin/system/claurst") {
      window.dispatchEvent(new Event("claurst:close"));
    }
    if (targetKey === "/admin/system/remote-browser") {
      window.dispatchEvent(new Event("remote-browser:close"));
    }
    cache.removeQueries({
      queryKey: [
        "article-editor",
        user,
        targetKey,
        Number(
          new URLSearchParams(
            tabUrls.current.get(targetKey)?.split("?")[1],
          ).get("site_id") || 1,
        ),
      ],
      exact: true,
    });
    setTabs((current) => {
      const targetIndex = current.indexOf(targetKey);
      const nextTabs = current.filter((path) => path !== targetKey);
      if (targetKey === activePath) {
        const nextActive = nextTabs[Math.max(0, targetIndex - 1)] ?? homePath;
        navigate(tabUrls.current.get(nextActive) ?? nextActive, {
          replace: true,
        });
      }
      return nextTabs.length > 0 ? nextTabs : [homePath];
    });
  };

  const items = tabs.map((path) => {
    const menu = findMenuByPath(path, visibleMenus);
    const label = menu ? tData(menu.label) : fallbackLabel(path);
    const parent = path.startsWith("/admin/system/content/articles/")
      ? "/admin/system/content"
      : path;
    const title = transactionLabel(
      parent,
      menu?.key ?? parent.split("/").pop() ?? parent,
      label,
      codes,
    );
    return {
      key: path,
      label: title,
      closable: path !== homePath,
    };
  });
  const go = (key: string) => {
    close();
    navigate(tabUrls.current.get(key) ?? key);
  };
  return (
    <>
      <Drawer
        placement="bottom"
        height="min(72dvh,600px)"
        rootClassName="mobile-open-tabs"
        open={open}
        title={t("已打开的标签页")}
        onClose={close}
      >
        {items.map((item) => (
          <div key={item.key} className="mobile-tab-row">
            <Button
              type="text"
              aria-current={activePath === item.key ? "page" : undefined}
              onClick={() => go(item.key)}
            >
              {item.label}
            </Button>
            {item.closable && (
              <Button
                type="text"
                aria-label={t("关闭标签页 {0}", item.label)}
                icon={<CloseOutlined />}
                onClick={() => closeTab(item.key)}
              />
            )}
          </div>
        ))}
      </Drawer>
      <div className="admin-tabs-bar">
        <Tabs
          hideAdd
          type="editable-card"
          size="small"
          activeKey={activePath}
          items={items}
          onChange={go}
          onEdit={(k, action) => {
            if (action === "remove" && typeof k === "string") closeTab(k);
          }}
        />
      </div>
    </>
  );
}

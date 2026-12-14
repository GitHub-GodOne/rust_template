import { useCallback, useMemo } from "react";
import { defaultAdminMenus, mergeMenuItems } from "../app/menu";
import { collectMenuDestinations } from "../app/menuDestinations";
import { t } from "../i18n";
import { useAuthStore } from "../stores/auth";

export function useMenuDestinations() {
  const codes = useAuthStore((state) => state.transactionCodes);
  const menus = useAuthStore((state) => state.menus);
  const roles = useAuthStore((state) => state.roles);
  const permissions = useAuthStore((state) => state.permissions);
  const visibleMenus = useMemo(
    () =>
      menus.length > 0
        ? mergeMenuItems(menus, defaultAdminMenus)
        : defaultAdminMenus,
    [menus],
  );
  const hasPermission = useCallback(
    (permission?: string) =>
      !permission ||
      roles.some((role) => role.code === "super_admin") ||
      permissions.includes(permission),
    [permissions, roles],
  );
  return useMemo(() => {
    const entries = collectMenuDestinations(visibleMenus, hasPermission, codes);
    if (!entries.some((item) => item.path === "/admin/profile")) {
      entries.push(
        ...collectMenuDestinations(
          [{ key: "profile", path: "/admin/profile", label: t("个人中心") }],
          hasPermission,
          codes,
        ),
      );
    }
    return entries;
  }, [hasPermission, visibleMenus, codes]);
}

import { tData } from "../i18n";
import type { AdminMenuItem } from "./menu";
import { transactionKey, transactionLabel } from "./transactionCode";

export type MenuDestination = {
  key: string;
  menuKey: string;
  label: string;
  path: string;
  icon?: string;
  searchText: string;
};

export function normalizeSearchText(value: string) {
  return value.normalize("NFKC").toLocaleLowerCase().trim();
}

export function collectMenuDestinations(
  menus: AdminMenuItem[],
  hasPermission: (permission?: string) => boolean,
  codes: Record<string, string>,
): MenuDestination[] {
  return menus.flatMap((item) => {
    if (!hasPermission(item.permission ?? item.permission_code)) {
      return [];
    }

    const label = transactionLabel(
      item.path,
      item.key,
      tData(item.label),
      codes,
    );
    const destination =
      item.path && !item.children?.length
        ? [
            {
              key: item.path,
              menuKey: transactionKey(item.path, item.key, codes),
              label,
              path: item.path,
              icon: item.icon,
              searchText: normalizeSearchText(label),
            },
          ]
        : [];

    return [
      ...destination,
      ...collectMenuDestinations(item.children ?? [], hasPermission, codes),
    ];
  });
}

import { useQuery } from "@tanstack/react-query";
import {
  type DbConnection,
  fetchDbConnections,
} from "../../../api/admin/dbManager";
import { fetchPreference } from "../../../api/preferences";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";

export function connectionLabel(connection: DbConnection) {
  return t(
    "已保存连接 · {0} · {1}",
    connection.name,
    connection.database_name?.trim() || t("未指定库名"),
  );
}

export function useDatabaseSources() {
  const user = useAuthStore((s) => s.user?.pid);
  const canList = useAuthStore((s) => s.hasPermission("system:database:list"));
  return useQuery({
    queryKey: ["db-connections", user],
    queryFn: fetchDbConnections,
    select: (connections) =>
      connections.filter((c) => c.db_type === "postgres"),
    enabled: canList,
  });
}

export function useBackupSource() {
  const user = useAuthStore((s) => s.user?.pid);
  return useQuery({
    queryKey: ["backup-source", user],
    queryFn: () => fetchPreference<{ connection_id: number }>("backup_source"),
  });
}

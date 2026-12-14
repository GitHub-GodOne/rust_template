import { PlusOutlined } from "@ant-design/icons";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button, Card, Select, Space, message } from "antd";
import { useState } from "react";
import type { DbConnection } from "../../../api/admin/dbManager";
import { resetPreference, savePreference } from "../../../api/preferences";
import { DataTable } from "../../../components/admin/DataTable";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { ConnectionModal } from "../database/ConnectionModal";
import {
  connectionLabel,
  useBackupSource,
  useDatabaseSources,
} from "./databaseSources";

export function DatabaseSourcesPanel() {
  const [editing, setEditing] = useState<DbConnection | null | undefined>(
    undefined,
  );
  const canManage = useAuthStore((s) =>
    s.hasPermission("system:database:manage"),
  );
  const sources = useDatabaseSources();
  const preference = useBackupSource();
  const client = useQueryClient();
  const save = useMutation({
    mutationFn: async (id: number | "project") => {
      if (id === "project") await resetPreference("backup_source");
      else await savePreference("backup_source", { connection_id: id });
    },
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: ["backup-source"] });
      message.success(t("默认备份库已保存"));
    },
  });
  const rows = sources.data ?? [];
  const selected = preference.data?.value?.connection_id;
  const choices = rows
    .filter((c) => c.database_name?.trim())
    .map((c) => ({ value: c.id, label: connectionLabel(c) }));
  return (
    <Space direction="vertical" size="middle" className="full-width">
      <Card
        title={t("数据库连接")}
        extra={
          canManage && (
            <Button
              type="primary"
              icon={<PlusOutlined />}
              onClick={() => setEditing(null)}
            >
              {t("新建连接")}
            </Button>
          )
        }
      >
        <DataTable<DbConnection>
          rowKey="id"
          size="small"
          loading={sources.isFetching}
          dataSource={rows}
          scroll={{ x: 500 }}
          pagination={{
            defaultPageSize: 8,
            pageSizeOptions: [8, 20, 50, 100],
            hideOnSinglePage: true,
          }}
          columns={[
            { title: t("连接名称"), dataIndex: "name" },
            {
              title: t("主机"),
              render: (_, c) => [c.host, c.port].filter(Boolean).join(":"),
            },
            {
              title: t("默认数据库"),
              render: (_, c) => c.database_name || t("未指定库名"),
            },
            ...(canManage
              ? [
                  {
                    title: t("操作"),
                    render: (_: unknown, c: DbConnection) => (
                      <Button type="link" onClick={() => setEditing(c)}>
                        {t("编辑")}
                      </Button>
                    ),
                  },
                ]
              : []),
          ]}
        />
      </Card>
      <Card title={t("我的默认备份库")}>
        <Select<number | "project">
          style={{ width: "100%", maxWidth: 520 }}
          showSearch
          optionFilterProp="label"
          loading={save.isPending || preference.isPending}
          disabled={
            !sources.isSuccess || !preference.isSuccess || save.isPending
          }
          value={selected ?? "project"}
          options={[
            { value: "project", label: t("当前项目数据库（默认）") },
            ...choices,
            ...(selected && !choices.some((c) => c.value === selected)
              ? [
                  {
                    value: selected,
                    label: t("已保存的备份连接不可用"),
                    disabled: true,
                  },
                ]
              : []),
          ]}
          onChange={(id) => save.mutate(id)}
        />
      </Card>
      {editing !== undefined && (
        <ConnectionModal
          open
          postgresOnly
          editing={editing}
          groups={rows.flatMap((c) => (c.group_name ? [c.group_name] : []))}
          onClose={() => setEditing(undefined)}
          onSaved={() => {
            setEditing(undefined);
            void client.invalidateQueries({ queryKey: ["db-connections"] });
          }}
        />
      )}
    </Space>
  );
}

import {
  skipToken,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { Card, Select, Space, Typography, message } from "antd";
import { useState } from "react";
import {
  type VisibilityResource,
  type VisibilityScope,
  fetchVisibility,
  setVisibility,
} from "../../../api/admin/resourceVisibility";
import { fetchRoles } from "../../../api/admin/roles";
import { DataTable } from "../../../components/admin/DataTable";
import { t } from "../../../i18n";

const resources: Record<VisibilityResource, string> = {
  commands: t("命令模板与工作流"),
  command_history: t("命令运行记录"),
  scheduled_tasks: t("定时任务"),
  project_cli: t("项目 CLI 运行记录"),
  chat_templates: t("聊天话术"),
};
const scopes: { value: VisibilityScope; label: string }[] = [
  { value: "owner", label: t("仅本人") },
  { value: "department", label: t("当前部门") },
  { value: "role", label: t("同租户且同角色") },
  { value: "tenant", label: t("同租户") },
];

export function VisibilityPanel() {
  const [keyword, setKeyword] = useState("");
  const [selected, setSelected] = useState<{ value: number; label: string }>();
  const client = useQueryClient();
  const roles = useQuery({
    queryKey: ["visibility-roles", keyword],
    queryFn: () => fetchRoles({ keyword, page_size: 50 }),
  });
  const grants = useQuery({
    queryKey: ["visibility", selected?.value],
    queryFn: selected ? () => fetchVisibility(selected.value) : skipToken,
  });
  const save = useMutation({
    mutationFn: setVisibility,
    onSuccess: async (_, variables) => {
      await client.invalidateQueries({
        queryKey: ["visibility", variables.role],
      });
      message.success(t("配置已保存"));
    },
  });
  return (
    <Card title={t("数据隔离")} className="admin-card">
      <Space direction="vertical" size="middle" className="full-width">
        <Select
          aria-label={t("选择角色")}
          placeholder={t("选择角色")}
          style={{ width: "min(100%, 360px)" }}
          value={selected}
          labelInValue
          showSearch
          filterOption={false}
          onSearch={setKeyword}
          loading={roles.isFetching}
          options={roles.data?.items.map((role) => ({
            value: role.id,
            label: role.name,
          }))}
          onChange={(option) => {
            setSelected(option);
            setKeyword("");
          }}
        />
        <Typography.Text type="secondary">
          {t(
            "共享范围仅用于查看。多个角色的范围合并生效，修改、执行和删除仍限本人。",
          )}
        </Typography.Text>
        {selected && (
          <DataTable
            pagination={false}
            size="small"
            rowKey="resource"
            loading={grants.isFetching}
            dataSource={
              grants.data
                ? (Object.keys(resources) as VisibilityResource[]).map(
                    (resource) => ({ resource, scope: grants.data[resource] }),
                  )
                : []
            }
            columns={[
              { title: t("功能"), render: (_, row) => resources[row.resource] },
              {
                title: t("可见范围"),
                render: (_, row) => (
                  <Select
                    aria-label={resources[row.resource]}
                    style={{ minWidth: 146 }}
                    value={row.scope}
                    disabled={save.isPending}
                    options={scopes}
                    onChange={(scope) =>
                      save.mutate({
                        role: selected.value,
                        resource: row.resource,
                        scope,
                      })
                    }
                  />
                ),
              },
            ]}
          />
        )}
      </Space>
    </Card>
  );
}

import { DeleteOutlined, PlusOutlined } from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Card,
  Col,
  Input,
  Popconfirm,
  Row,
  Space,
  Spin,
  Switch,
  message,
} from "antd";
import type { FileRootRecord } from "../../../api/admin/files";
import {
  type SaveSettingParams,
  type SettingRecord,
  createSetting,
  fetchSettings,
  updateSetting,
} from "../../../api/admin/settings";
import { Form } from "../../../components/Form";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";

const key = "file_manager.roots";
const queryKey = ["admin-settings", key];

function parseRoots(value: string): FileRootRecord[] | null {
  try {
    const rows = JSON.parse(value);
    return Array.isArray(rows) &&
      rows.every(
        (row) =>
          row &&
          ["key", "name", "url_path", "local_root"].every(
            (k) => typeof row[k] === "string",
          ) &&
          typeof row.enabled === "boolean",
      )
      ? rows
      : null;
  } catch {
    return null;
  }
}

export function FileRootsPanel() {
  const query = useQuery({
    queryKey,
    queryFn: async () =>
      (await fetchSettings({ keyword: key, page_size: 100 })).items.find(
        (item) => item.key === key,
      ) ?? null,
    refetchOnWindowFocus: false,
  });
  if (query.isError)
    return (
      <Alert
        type="error"
        message={t("无法读取文件管理根目录")}
        action={<Button onClick={() => query.refetch()}>{t("重试")}</Button>}
      />
    );
  if (query.isPending) return <Spin />;
  const initial = parseRoots(query.data?.value ?? "[]");
  if (!initial)
    return (
      <Alert type="error" message={t("原有根目录配置格式错误，已阻止覆盖")} />
    );
  return (
    <RootForm
      key={query.data?.id ?? "new"}
      record={query.data}
      initial={initial}
    />
  );
}

function RootForm({
  record,
  initial,
}: { record: SettingRecord | null; initial: FileRootRecord[] }) {
  const canSave = useAuthStore((s) =>
    s.hasPermission(record ? "system:setting:update" : "system:setting:create"),
  );
  const cache = useQueryClient();
  const [form] = Form.useForm<{ roots: FileRootRecord[] }>();
  const save = useMutation({
    mutationFn: async ({ roots }: { roots: FileRootRecord[] }) => {
      const value = JSON.stringify(
        roots.map((row) => ({
          ...row,
          key: row.key.trim(),
          name: row.name.trim(),
          url_path: row.url_path.trim().replace(/\/+$/, ""),
          local_root: row.local_root.trim(),
        })),
      );
      const payload: SaveSettingParams = {
        key,
        value,
        name: record?.name ?? t("文件管理根目录"),
        group_key: record?.group_key ?? "file_manager",
        value_type: "json",
        default_value: record?.default_value ?? "[]",
        description: record?.description,
        is_public: false,
        is_builtin: true,
        is_encrypted: false,
        sort_order: record?.sort_order ?? 180,
      };
      return record
        ? updateSetting(record.id, payload)
        : createSetting(payload);
    },
    onSuccess: async (saved) => {
      message.success(t("文件根目录已保存"));
      if (saved?.value)
        form.setFieldsValue({ roots: parseRoots(saved.value) ?? [] });
      await Promise.all(
        ["admin-settings", "admin-file-roots", "admin-file-browser"].map((k) =>
          cache.invalidateQueries({ queryKey: [k] }),
        ),
      );
    },
  });
  const required = { required: true, whitespace: true, message: t("不能为空") };
  const unique = (field: "key" | "url_path") => ({
    validator: async (_: unknown, value?: string) => {
      const normalize = (s?: string) =>
        field === "key" ? s?.trim() : s?.trim().replace(/\/+$/, "");
      if (
        value &&
        form
          .getFieldValue("roots")
          .filter(
            (r: FileRootRecord) => normalize(r?.[field]) === normalize(value),
          ).length > 1
      )
        throw new Error(t("不能重复"));
    },
  });
  return (
    <Form
      form={form}
      layout="vertical"
      initialValues={{ roots: initial }}
      onFinish={(values) => save.mutate(values)}
      disabled={!canSave || save.isPending}
    >
      <Form.List name="roots">
        {(fields, { add, remove }) => (
          <Space direction="vertical" size="middle" className="full-width">
            {fields.map(({ name, key }) => (
              <Card key={key} size="small">
                <Row gutter={14} align="top">
                  <Col xs={12} xl={4}>
                    <Form.Item
                      label={t("目录名称")}
                      name={[name, "name"]}
                      rules={[required]}
                    >
                      <Input placeholder={t("公共资源")} />
                    </Form.Item>
                  </Col>
                  <Col xs={12} xl={4}>
                    <Form.Item
                      label={t("目录标识")}
                      name={[name, "key"]}
                      rules={[
                        required,
                        unique("key"),
                        { pattern: /^[^|]+$/, message: t("不能包含竖线") },
                      ]}
                    >
                      <Input placeholder="public-assets" />
                    </Form.Item>
                  </Col>
                  <Col xs={24} md={8} xl={4}>
                    <Form.Item
                      label={t("URL 路径")}
                      name={[name, "url_path"]}
                      rules={[
                        required,
                        unique("url_path"),
                        {
                          pattern: /^\/[^/?#\\][^?#\\]*$/,
                          message: t("请填写以 / 开头的路径"),
                        },
                      ]}
                    >
                      <Input placeholder="/assets" />
                    </Form.Item>
                  </Col>
                  <Col xs={24} md={16} xl={8}>
                    <Form.Item
                      label={t("本地目录")}
                      name={[name, "local_root"]}
                      rules={[required]}
                    >
                      <Input placeholder="storage/file-manager/assets" />
                    </Form.Item>
                  </Col>
                  <Col xs={12} xl={2}>
                    <Form.Item
                      label={t("启用")}
                      name={[name, "enabled"]}
                      valuePropName="checked"
                    >
                      <Switch />
                    </Form.Item>
                  </Col>
                  <Col xs={12} xl={2}>
                    <Form.Item label=" ">
                      <Popconfirm
                        title={t("移除此映射？磁盘文件将保留")}
                        onConfirm={() => remove(name)}
                        disabled={!canSave}
                      >
                        <Button
                          danger
                          type="text"
                          aria-label={t("移除目录")}
                          icon={<DeleteOutlined />}
                        />
                      </Popconfirm>
                    </Form.Item>
                  </Col>
                </Row>
              </Card>
            ))}
            {canSave && (
              <Space wrap>
                <Button
                  icon={<PlusOutlined />}
                  onClick={() => add({ enabled: true })}
                >
                  {t("添加目录")}
                </Button>
                <Button
                  type="primary"
                  htmlType="submit"
                  loading={save.isPending}
                >
                  {t("保存")}
                </Button>
              </Space>
            )}
          </Space>
        )}
      </Form.List>
    </Form>
  );
}

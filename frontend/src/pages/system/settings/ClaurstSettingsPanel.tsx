import { DeleteOutlined, PlusOutlined } from "@ant-design/icons";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Button,
  Card,
  Checkbox,
  Col,
  Form,
  Input,
  InputNumber,
  Row,
  Select,
  Space,
  Spin,
  Switch,
  Table,
  Typography,
  message,
} from "antd";
import { useState } from "react";
import type { Workspace } from "../../../api/admin/claurst";
import {
  type ServerSettings,
  type SettingsResponse,
  type WorkbenchConnection,
  effortLevels,
  getClaurstSettings,
  permissionModes,
  saveClaurstSettings,
} from "../../../api/admin/claurst";
import { fetchUsers } from "../../../api/admin/users";
import { savePreference } from "../../../api/preferences";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { reportError } from "../../../utils/diagnostics";
import { ModelField } from "../claurst/ModelField";
import type { Preferences } from "../claurst/protocol";
import { useWorkbenchSettings } from "../claurst/useWorkbenchSettings";
import { ClaurstRunSettings } from "./ClaurstRunSettings";

function personalOptions(extras: Preferences["extras"]) {
  return Object.fromEntries(
    Object.entries(extras ?? {}).filter(
      ([, value]) => value != null && value !== "",
    ),
  );
}

export function ClaurstSettingsPanel() {
  const pid = useAuthStore((s) => s.user?.pid);
  const { query: work, options } = useWorkbenchSettings(pid);
  const query = useQuery({
    queryKey: ["claurst-settings", pid],
    queryFn: getClaurstSettings,
    staleTime: 30000,
  });
  if (query.isError || options.isError || work.isError)
    return (
      <Button
        onClick={() => {
          void query.refetch();
          void options.refetch();
          void work.refetch();
        }}
      >
        {t("重新加载")}
      </Button>
    );
  if (!work.data || !options.data || !pid || !query.data) return <Spin />;
  return (
    <Editor
      key={pid}
      pid={pid}
      details={work.data}
      extras={options.data}
      config={query.data}
      refresh={() => void query.refetch()}
    />
  );
}

function QuotaEditor({
  usage,
  refresh,
}: { usage: SettingsResponse["usage"]; refresh: () => void }) {
  const [page, setPage] = useState(1);
  const [keyword, setKeyword] = useState("");
  const accounts = useQuery({
    queryKey: ["claurst-accounts", page, keyword],
    queryFn: () => fetchUsers({ page, page_size: 5, keyword }),
  });
  return (
    <Card
      title={t("账号用量")}
      extra={
        <Button type="text" onClick={refresh}>
          {t("刷新")}
        </Button>
      }
    >
      <Form.Item
        label={t("默认每日任务上限")}
        name={["quota", "daily_limit"]}
        extra={t(
          "按服务器本地日期重置。工作台和群聊共用额度，0 表示停用，默认留空不限次数。",
        )}
      >
        <InputNumber
          min={0}
          max={1000000000}
          precision={0}
          placeholder={t("不限")}
          style={{ width: 160 }}
        />
      </Form.Item>
      <Input.Search
        placeholder={t("搜索账号")}
        allowClear
        onSearch={(v) => {
          setKeyword(v.trim());
          setPage(1);
        }}
        style={{ maxWidth: 320, marginBottom: 12 }}
      />
      <Table
        size="small"
        rowKey="id"
        loading={accounts.isFetching}
        dataSource={accounts.data?.items ?? []}
        tableLayout="fixed"
        pagination={{
          current: page,
          total: accounts.data?.total ?? 0,
          pageSize: 5,
          onChange: setPage,
          showSizeChanger: false,
          simple: true,
        }}
        columns={[
          {
            title: t("账号"),
            ellipsis: true,
            render: (_, user) => (
              <span title={user.email}>
                {user.name}
                <Typography.Text
                  type="secondary"
                  style={{ display: "block", fontSize: 12 }}
                  ellipsis
                >
                  {user.email}
                </Typography.Text>
              </span>
            ),
          },
          {
            title: t("今日已用"),
            width: 78,
            align: "center",
            render: (_, user) => usage[user.id] ?? 0,
          },
          {
            title: t("每日上限"),
            width: 118,
            render: (_, user) => (
              <Form.Item noStyle name={["quota", "users", String(user.id)]}>
                <InputNumber
                  aria-label={t("{0} 每日上限", user.email)}
                  placeholder={t("跟随默认")}
                  precision={0}
                  min={0}
                  max={1000000000}
                  style={{ width: "100%" }}
                />
              </Form.Item>
            ),
          },
        ]}
      />
    </Card>
  );
}

function ConnectionFields({
  saved,
  hasKey,
  enabled,
  work = false,
}: {
  saved?: WorkbenchConnection | null;
  hasKey: boolean;
  enabled?: boolean;
  work?: boolean;
}) {
  const form = Form.useFormInstance();
  const name = (field: string) => (work ? ["workbench", field] : [field]);
  const provider = Form.useWatch(name("provider"), form);
  const base = Form.useWatch(name("api_base"), form);
  const key = Form.useWatch(name("api_key"), form);
  const clear = Form.useWatch(name("clear_key"), form);
  return (
    <Row gutter={16}>
      <Col xs={24} md={8}>
        <Form.Item
          label={t("模型提供商")}
          name={name("provider")}
          rules={[{ required: enabled }]}
        >
          <Select
            disabled={clear && work}
            options={[
              { value: "anthropic", label: "Anthropic" },
              { value: "openai", label: t("OpenAI 兼容") },
              ...(work ? [{ value: "google", label: "Google" }] : []),
            ]}
          />
        </Form.Item>
      </Col>
      <Col xs={24} md={16}>
        <Form.Item
          name={name("api_base")}
          label="API Base URL"
          rules={[{ required: !!enabled || !!key, whitespace: true }]}
        >
          <Input
            disabled={clear && work}
            placeholder={
              provider === "openai"
                ? "https://api.openai.com/v1"
                : provider === "google"
                  ? "https://generativelanguage.googleapis.com/v1beta"
                  : "https://api.anthropic.com"
            }
            allowClear
          />
        </Form.Item>
      </Col>
      <Col xs={24} md={12}>
        <Form.Item
          name={name("api_key")}
          label="API Key"
          rules={[
            {
              required:
                work &&
                !clear &&
                !!base &&
                !(
                  hasKey &&
                  saved?.api_base === base &&
                  saved?.provider === provider
                ),
              whitespace: true,
            },
          ]}
          extra={
            hasKey ? (
              <Form.Item
                name={name("clear_key")}
                valuePropName="checked"
                noStyle
              >
                <Checkbox>
                  {work ? t("清除工作台连接") : t("清除已保存的密钥")}
                </Checkbox>
              </Form.Item>
            ) : null
          }
        >
          <Input.Password
            autoComplete="new-password"
            disabled={clear}
            placeholder={
              hasKey
                ? t("已保存，留空保持不变")
                : work
                  ? t("输入工作台密钥")
                  : t("输入机器人专用密钥")
            }
            allowClear
          />
        </Form.Item>
      </Col>
      <Col xs={24} md={12}>
        <ModelField
          required={enabled}
          name={name("model")}
          provider={provider}
          api_base={base ?? ""}
          api_key={clear ? "" : (key ?? "")}
          saved_bot_key={
            !work &&
            !clear &&
            hasKey &&
            provider === saved?.provider &&
            base === saved?.api_base
          }
          saved_workbench_key={
            work &&
            !clear &&
            hasKey &&
            provider === saved?.provider &&
            base === saved?.api_base
          }
        />
      </Col>
    </Row>
  );
}

function NetworkFields({ config }: { config: SettingsResponse }) {
  const form = Form.useFormInstance<ServerSettings>();
  const provider = Form.useWatch(["network", "provider"], form);
  const needsKey = provider === "brave" || provider === "serply";
  const saved =
    config.has_search_key && config.settings.network?.provider === provider;
  return (
    <Card title={t("联网搜索")}>
      <Row gutter={16}>
        <Col xs={24} md={12}>
          <Form.Item name={["network", "provider"]} label={t("搜索引擎")}>
            <Select
              onChange={() => {
                form.setFieldValue(["network", "api_key"], "");
                form.setFieldValue(["network", "clear_key"], false);
              }}
              options={[
                {
                  label: t("远程浏览器"),
                  options: [
                    { value: "bing", label: "Bing" },
                    { value: "duck_duck_go", label: "DuckDuckGo" },
                    { value: "baidu", label: t("百度") },
                  ],
                },
                {
                  label: t("搜索服务"),
                  options: [
                    { value: "searxng", label: "SearXNG" },
                    { value: "brave", label: "Brave Search" },
                    { value: "serply", label: "Serply" },
                  ],
                },
              ]}
            />
          </Form.Item>
        </Col>
        <Col xs={24} md={12}>
          {provider === "searxng" ? (
            <Form.Item
              name={["network", "endpoint"]}
              label={t("服务地址")}
              rules={[{ required: true, whitespace: true }]}
            >
              <Input placeholder="https://search.example.com" />
            </Form.Item>
          ) : needsKey ? (
            <Form.Item
              name={["network", "api_key"]}
              label="Search API Key"
              extra={
                saved && (
                  <Form.Item
                    name={["network", "clear_key"]}
                    noStyle
                    valuePropName="checked"
                  >
                    <Checkbox>{t("清除已保存的密钥")}</Checkbox>
                  </Form.Item>
                )
              }
            >
              <Input.Password
                autoComplete="new-password"
                placeholder={saved ? t("已保存，留空保持不变") : "API Key"}
              />
            </Form.Item>
          ) : (
            <Typography.Paragraph type="secondary">
              {t(
                "通过独立的临时浏览器搜索，无需搜索密钥。仅支持公开的 HTTPS 网页。",
              )}
            </Typography.Paragraph>
          )}
        </Col>
      </Row>
      <Form.Item name={["network", "trust_fake_ip"]} valuePropName="checked">
        <Checkbox>
          {t(
            "兼容 Fake-IP 代理（仅在服务器信任 198.18.0.0/15 虚拟地址时开启）",
          )}
        </Checkbox>
      </Form.Item>
      <Row gutter={[24, 16]}>
        {(
          [
            [t("工作台"), "search", "read"],
            [t("群聊机器人"), "group_search", "group_read"],
          ] as const
        ).map(([label, search, read]) => (
          <Col key={search} xs={24} md={12}>
            <Space direction="vertical" size={12}>
              <Typography.Text strong>{label}</Typography.Text>
              <Space wrap size={20}>
                {(
                  [
                    [search, t("联网搜索")],
                    [read, t("读取网页")],
                  ] as const
                ).map(([name, title]) => (
                  <Space key={name}>
                    <Form.Item
                      name={["network", name]}
                      noStyle
                      valuePropName="checked"
                    >
                      <Switch aria-label={`${label} · ${title}`} />
                    </Form.Item>
                    {title}
                  </Space>
                ))}
              </Space>
            </Space>
          </Col>
        ))}
      </Row>
    </Card>
  );
}

function Editor({
  config,
  details,
  extras,
  pid,
  refresh,
}: {
  config: SettingsResponse;
  details: Workspace;
  extras: Preferences["extras"];
  pid: string;
  refresh: () => void;
}) {
  const initial = config.settings;
  const defaults = (settings: ServerSettings) => ({
    ...settings,
    defaults: settings.defaults ?? {
      permission: "bypass-permissions" as const,
      effort: "high" as const,
    },
    provider: settings.provider || "anthropic",
    clear_key: false,
    api_key: "",
    workbench: {
      provider: "anthropic",
      api_base: "",
      model: "",
      ...settings.workbench,
      api_key: "",
      clear_key: false,
    },
    network: {
      provider: "bing" as const,
      search: true,
      read: true,
      group_search: false,
      group_read: false,
      endpoint: "",
      trust_fake_ip: false,
      ...settings.network,
      api_key: "",
      clear_key: false,
    },
    quota: settings.quota ?? { daily_limit: null, users: {} },
  });
  const [form] = Form.useForm<
    ServerSettings & { extras: Preferences["extras"] }
  >();
  const cache = useQueryClient();
  const [busy, setBusy] = useState(false);
  const enabled = Form.useWatch("enabled", form);
  const save = async () => {
    const { extras: advanced, ...data } = form.getFieldsValue(true);
    const personal = personalOptions(advanced);
    const quota = {
      daily_limit: data.quota?.daily_limit ?? null,
      users: Object.fromEntries(
        Object.entries(data.quota?.users ?? {}).filter(
          ([, limit]) => limit != null,
        ),
      ),
    };
    setBusy(true);
    try {
      const result = await saveClaurstSettings({
        ...data,
        quota,
        directories: data.directories ?? [],
      });
      cache.setQueryData(["claurst-settings", pid], result);
      await savePreference("claurst_options", personal);
      cache.setQueryData(["claurst", pid, "options"], personal);
      form.setFieldsValue(defaults(result.settings));
      await Promise.all(
        ["claurst", "im-conversation"].map((name) =>
          cache.invalidateQueries({ queryKey: [name] }),
        ),
      );
      message.success(t("已保存"));
    } catch (e) {
      reportError(t("保存 Claurst 设置失败"), e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Form
      layout="vertical"
      form={form}
      onFinish={save}
      initialValues={{ ...defaults(initial), extras }}
      style={{ maxWidth: 920 }}
    >
      <Space direction="vertical" size={16} style={{ width: "100%" }}>
        <Card title={t("工作台模型连接")}>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item
                name={["defaults", "permission"]}
                label={t("默认权限")}
                tooltip={t(
                  "bypass-permissions 允许工作台直接执行工具，群聊机器人不继承此权限。",
                )}
              >
                <Select
                  options={permissionModes.map((value) => ({
                    value,
                    label: value,
                  }))}
                />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item name={["defaults", "effort"]} label={t("推理强度")}>
                <Select
                  options={effortLevels.map((value) => ({
                    value,
                    label: value,
                  }))}
                />
              </Form.Item>
            </Col>
          </Row>
          <ConnectionFields
            saved={initial.workbench}
            hasKey={config.has_workbench_key}
            work
          />
        </Card>
        <Card title={t("个人运行设置")} className="cl-run-settings">
          <ClaurstRunSettings details={details} />
        </Card>
        <NetworkFields config={config} />
        <Card title={t("服务器工作目录")}>
          <Form.List name="directories">
            {(fields, { add, remove }) => (
              <>
                {fields.map(({ name, key }) => (
                  <Row key={key} gutter={12} align="middle">
                    <Col xs={24} sm={7}>
                      <Form.Item
                        name={[name, "name"]}
                        rules={[{ required: true, whitespace: true }]}
                      >
                        <Input
                          maxLength={80}
                          aria-label={t("目录名称")}
                          placeholder={t("目录名称")}
                        />
                      </Form.Item>
                    </Col>
                    <Col flex="1">
                      <Form.Item
                        name={[name, "path"]}
                        rules={[{ required: true, whitespace: true }]}
                      >
                        <Input
                          aria-label={t("服务器绝对路径")}
                          placeholder={t("服务器绝对路径")}
                        />
                      </Form.Item>
                    </Col>
                    <Col>
                      <Form.Item>
                        <Button
                          type="text"
                          danger
                          icon={<DeleteOutlined />}
                          aria-label={t("移除目录")}
                          onClick={() => remove(name)}
                        />
                      </Form.Item>
                    </Col>
                  </Row>
                ))}
                <Space wrap>
                  <Button
                    icon={<PlusOutlined />}
                    onClick={() => add({ name: "", path: "" })}
                  >
                    {t("添加目录")}
                  </Button>
                  <Typography.Text type="secondary">
                    {fields.length
                      ? t("首次使用默认选择第一个目录")
                      : t("未配置时使用后台项目目录")}
                  </Typography.Text>
                </Space>
              </>
            )}
          </Form.List>
        </Card>
        <Card
          title={t("群聊机器人")}
          extra={
            <Form.Item name="enabled" noStyle valuePropName="checked">
              <Switch aria-label={t("启用群聊机器人")} />
            </Form.Item>
          }
        >
          <Typography.Paragraph type="secondary">
            {t(
              "启用后，群主可在群聊信息中添加 Claurst。仅响应 @Claurst 的任务，联网权限在上方单独设置。",
            )}
          </Typography.Paragraph>
          <ConnectionFields
            saved={initial}
            enabled={enabled}
            hasKey={config.has_key}
          />
        </Card>
        <QuotaEditor usage={config.usage} refresh={refresh} />
        <Button type="primary" htmlType="submit" loading={busy}>
          {t("保存")}
        </Button>
      </Space>
    </Form>
  );
}

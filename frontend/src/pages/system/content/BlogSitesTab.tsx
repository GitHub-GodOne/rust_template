import { PlusOutlined, ReloadOutlined } from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Col,
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Row,
  Select,
  Space,
  Switch,
  Tag,
  Typography,
  message,
} from "antd";
import { useState } from "react";
import {
  type BlogSite,
  type SiteSettings,
  listBlogSites,
  removeBlogSite,
  saveBlogSite,
} from "../../../api/admin/blogSites";
import { Form } from "../../../components/Form";
import { DataTable } from "../../../components/admin/DataTable";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";

export const sitesKey = ["admin-blog-sites"];
export function useBlogSites() {
  return useQuery({
    queryKey: sitesKey,
    queryFn: listBlogSites,
    staleTime: 15000,
  });
}
export function siteFrom(params: URLSearchParams) {
  const id = Number(params.get("site_id") ?? 1);
  return Number.isSafeInteger(id) && id > 0 ? id : 0;
}
type PickerProps = {
  query: ReturnType<typeof useBlogSites>;
  select: (id: number, tab?: string) => void;
};

function siteUrl(site: BlogSite) {
  if (site.public_url) return site.public_url;
  const host =
    site.binding === "127.0.0.1" || site.binding === "::1"
      ? "localhost"
      : window.location.hostname;
  return `http://${host}:${site.port}`;
}

export function SitePicker({
  query,
  id,
  select,
}: PickerProps & { id: number }) {
  const current = query.data?.find((s) => s.id === id);
  return (
    <Space wrap>
      <Select
        loading={query.isLoading}
        showSearch
        optionFilterProp="label"
        aria-label={t("切换博客")}
        style={{ width: "min(240px, 62vw)" }}
        value={current?.id}
        placeholder={t("选择博客站点")}
        onChange={(value) => select(value)}
        options={query.data?.map((s) => ({
          value: s.id,
          label: `${s.name} · ${s.port}`,
        }))}
      />
      {current?.enabled && current.running !== false && (
        <Button
          href={siteUrl(current)}
          target="_blank"
          rel="noopener noreferrer"
        >
          {t("访问博客")}
        </Button>
      )}
    </Space>
  );
}

function settings(site: BlogSite): SiteSettings {
  return {
    name: site.name,
    binding: site.binding,
    port: site.port,
    public_url: site.public_url,
    enabled: site.enabled,
  };
}

export function BlogSitesTab({
  query,
  select,
  selected,
}: PickerProps & { selected: number }) {
  const canManage = useAuthStore(
    (s) =>
      s.roles.some((r) => r.code === "super_admin") &&
      s.hasPermission("system:content_article:update"),
  );
  const [form] = Form.useForm<SiteSettings>();
  const [editing, setEditing] = useState<BlogSite>();
  const [open, setOpen] = useState(false);
  const cache = useQueryClient();
  function edit(site?: BlogSite) {
    setEditing(site);
    form.resetFields();
    form.setFieldsValue(
      site
        ? settings(site)
        : { name: "", binding: "127.0.0.1", enabled: true, public_url: "" },
    );
    setOpen(true);
  }
  const refresh = () => cache.invalidateQueries({ queryKey: sitesKey });
  const save = useMutation({
    mutationFn: saveBlogSite,
    onSuccess: async (site, variables) => {
      setOpen(false);
      await refresh();
      if (!variables.id) select(site.id, "categories");
      message.success(t("站点已保存"));
    },
  });
  const remove = useMutation({
    mutationFn: removeBlogSite,
    onSuccess: async (_, id) => {
      if (selected === id) select(1, "sites");
      await refresh();
      message.success(t("站点已删除"));
    },
  });
  return (
    <Space direction="vertical" size="middle" style={{ width: "100%" }}>
      <Space wrap>
        {canManage && (
          <Button type="primary" icon={<PlusOutlined />} onClick={() => edit()}>
            {t("新建博客")}
          </Button>
        )}
        <Button
          icon={<ReloadOutlined />}
          loading={query.isFetching}
          onClick={() => query.refetch()}
        >
          {t("刷新")}
        </Button>
      </Space>
      <DataTable<BlogSite>
        rowKey="id"
        loading={query.isLoading}
        dataSource={query.data ?? []}
        scroll={{ x: 820 }}
        pagination={false}
        columns={[
          {
            title: t("站点名称"),
            dataIndex: "name",
            render: (_, s) => (
              <Space wrap>
                <Button
                  type="link"
                  style={{ padding: 0 }}
                  onClick={() => select(s.id, "articles")}
                >
                  {s.name}
                </Button>
                {s.id === 1 && <Tag>{t("默认站点")}</Tag>}
              </Space>
            ),
          },
          {
            title: t("监听地址"),
            render: (_, s) => (
              <Typography.Text code>
                {s.binding.includes(":") ? `[${s.binding}]` : s.binding}:
                {s.port}
              </Typography.Text>
            ),
          },
          {
            title: t("公开地址"),
            render: (_, s) =>
              s.enabled ? (
                <a href={siteUrl(s)} target="_blank" rel="noreferrer">
                  {siteUrl(s)}
                </a>
              ) : (
                siteUrl(s)
              ),
          },
          {
            title: t("状态"),
            render: (_, s) =>
              s.error ? (
                <Typography.Text type="danger">{s.error}</Typography.Text>
              ) : !s.enabled ? (
                <Tag>{t("已停用")}</Tag>
              ) : s.running === null ? (
                <Tag>{t("独立运行")}</Tag>
              ) : s.running ? (
                <Tag color="green">{t("运行中")}</Tag>
              ) : (
                <Tag color="orange">{t("未运行")}</Tag>
              ),
          },
          {
            title: t("操作"),
            key: "actions",
            fixed: "right",
            width: 230,
            render: (_, s) => (
              <Space>
                <Button size="small" onClick={() => select(s.id, "articles")}>
                  {t("内容管理")}
                </Button>
                {canManage && (
                  <Button
                    size="small"
                    aria-haspopup="dialog"
                    onClick={() => edit(s)}
                  >
                    {t("编辑")}
                  </Button>
                )}
                {canManage && s.id !== 1 && (
                  <Popconfirm
                    title={t("删除此空站点？")}
                    onConfirm={() => remove.mutateAsync(s.id)}
                  >
                    <Button danger size="small">
                      {t("删除")}
                    </Button>
                  </Popconfirm>
                )}
              </Space>
            ),
          },
        ]}
      />
      <Modal
        open={open}
        title={editing ? t("编辑博客") : t("新建博客")}
        onCancel={() => setOpen(false)}
        onOk={() => form.submit()}
        okText={t("保存")}
        confirmLoading={save.isPending}
      >
        {editing?.inherited && (
          <Alert
            type="info"
            showIcon
            style={{ marginBottom: 16 }}
            message={t(
              "保存后，默认站点将使用这里的监听配置，覆盖配置文件中的对应项。",
            )}
          />
        )}
        <Form
          form={form}
          layout="vertical"
          onFinish={(values) => save.mutate({ id: editing?.id, values })}
        >
          <Form.Item
            name="name"
            label={t("站点名称")}
            rules={[{ required: true }]}
          >
            <Input maxLength={80} />
          </Form.Item>
          <Row gutter={12}>
            <Col span={15}>
              <Form.Item
                name="binding"
                label={t("监听 IP")}
                rules={[{ required: true }]}
              >
                <Input placeholder="127.0.0.1" />
              </Form.Item>
            </Col>
            <Col span={9}>
              <Form.Item
                name="port"
                label={t("监听端口")}
                rules={[
                  { required: true },
                  {
                    validator: (_, value) =>
                      query.data?.some(
                        (s) => s.port === value && s.id !== editing?.id,
                      )
                        ? Promise.reject(new Error(t("端口已分配")))
                        : Promise.resolve(),
                  },
                ]}
              >
                <InputNumber
                  style={{ width: "100%" }}
                  min={1}
                  max={65535}
                  precision={0}
                />
              </Form.Item>
            </Col>
          </Row>
          <Form.Item
            name="public_url"
            label={t("博客公开地址")}
            extra={t("用于 RSS 和站点地图，留空默认使用本机地址。")}
          >
            <Input placeholder="https://blog.example.com" />
          </Form.Item>
          <Form.Item name="enabled" valuePropName="checked" label={t("启用")}>
            <Switch />
          </Form.Item>
        </Form>
      </Modal>
    </Space>
  );
}

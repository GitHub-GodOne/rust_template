import {
  BookOutlined,
  DeleteOutlined,
  EditOutlined,
  PlusOutlined,
  SendOutlined,
  StopOutlined,
} from "@ant-design/icons";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Select,
  Space,
  Switch,
  Tabs,
  Tag,
  message,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import { useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import {
  type ContentArticleRecord,
  type ContentCategoryRecord,
  type SaveContentCategoryParams,
  contentApi,
} from "../../../api/admin/content";
import { Form } from "../../../components/Form";
import { CrudPage } from "../../../components/admin/CrudPage";
import { CrudToolbar } from "../../../components/admin/CrudToolbar";
import { DataTable } from "../../../components/admin/DataTable";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { useServerPagination } from "../../../components/admin/useServerPagination";
import { useTableQuery } from "../../../components/admin/useTableQuery";
import { t } from "../../../i18n";
import { BlogAppearanceTab } from "./BlogAppearanceTab";
import { BlogCommentsTab } from "./BlogCommentsTab";
import {
  BlogSitesTab,
  SitePicker,
  siteFrom,
  useBlogSites,
} from "./BlogSitesTab";

const statusOptions = [
  { value: "draft", label: t("草稿") },
  { value: "published", label: t("已发布") },
  { value: "archived", label: t("已归档") },
];

const statusLabels: Record<string, { label: string; color: string }> = {
  draft: { label: t("草稿"), color: "default" },
  published: { label: t("已发布"), color: "green" },
  archived: { label: t("已归档"), color: "orange" },
};

export function ContentPage() {
  const [params, setParams] = useSearchParams();
  const tab = params.get("tab");
  const sites = useBlogSites();
  const siteId = siteFrom(params);
  const activeTab =
    tab && ["articles", "appearance", "comments", "sites"].includes(tab)
      ? tab
      : "categories";
  const select = (id: number, tab = activeTab) =>
    setParams({ site_id: String(id), tab }, { replace: true });

  return (
    <CrudPage
      title={t("内容管理")}
      subtitle={t("维护后台模板的内容栏目、文章草稿、发布状态与 SEO 信息")}
      breadcrumb={[t("系统管理"), t("内容管理")]}
      icon={<BookOutlined />}
      extra={<SitePicker query={sites} id={siteId} select={select} />}
    >
      <Tabs
        key={siteId}
        activeKey={activeTab}
        onChange={(tab) => select(siteId, tab)}
        items={[
          {
            key: "categories",
            label: t("栏目管理"),
            children: <ContentCategoriesTab siteId={siteId} />,
          },
          {
            key: "articles",
            label: t("文章管理"),
            children: <ContentArticlesTab siteId={siteId} />,
          },
          {
            key: "appearance",
            label: t("博客外观"),
            children: <BlogAppearanceTab siteId={siteId} />,
          },
          {
            key: "comments",
            label: t("评论"),
            children: <BlogCommentsTab siteId={siteId} />,
          },
          {
            key: "sites",
            label: t("博客站点"),
            children: (
              <BlogSitesTab query={sites} selected={siteId} select={select} />
            ),
          },
        ]}
      />
    </CrudPage>
  );
}

function ContentCategoriesTab({ siteId }: { siteId: number }) {
  const {
    fetchContentCategories,
    createContentCategory,
    updateContentCategory,
    deleteContentCategory,
  } = contentApi(siteId);
  const {
    page,
    setPage,
    pageSize,
    onChange: changePage,
  } = useServerPagination();
  const [keyword, setKeyword] = useState("");
  const [enabled, setEnabled] = useState<boolean>();
  const [editing, setEditing] = useState<ContentCategoryRecord | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [form] = Form.useForm<SaveContentCategoryParams>();
  const queryClient = useQueryClient();

  const categoriesQuery = useTableQuery(
    ["admin-content-categories", siteId],
    fetchContentCategories,
    {
      page,
      page_size: pageSize,
      keyword: keyword || undefined,
      enabled,
    },
  );

  const saveMutation = useMutation({
    mutationFn: (values: SaveContentCategoryParams) =>
      editing
        ? updateContentCategory(editing.id, values)
        : createContentCategory(values),
    onSuccess: () => {
      message.success(t("栏目已保存"));
      setFormOpen(false);
      setEditing(null);
      queryClient.invalidateQueries({
        queryKey: ["admin-content-categories", siteId],
      });
    },
  });

  const deleteMutation = useMutation({
    mutationFn: deleteContentCategory,
    onSuccess: () => {
      message.success(t("栏目已删除"));
      queryClient.invalidateQueries({
        queryKey: ["admin-content-categories", siteId],
      });
    },
  });

  const columns: ColumnsType<ContentCategoryRecord> = [
    { title: t("名称"), dataIndex: "name", width: 180 },
    { title: "Slug", dataIndex: "slug", width: 180 },
    {
      title: t("启用"),
      dataIndex: "enabled",
      width: 90,
      render: (value) => <Switch checked={value} disabled />,
    },
    { title: t("排序"), dataIndex: "sort_order", width: 90 },
    { title: t("更新时间"), dataIndex: "updated_at", width: 220 },
    {
      title: t("操作"),
      key: "actions",
      width: 180,
      render: (_, record) => (
        <Space wrap>
          <PermissionButton
            size="small"
            icon={<EditOutlined />}
            permission="system:content_category:update"
            onClick={() => {
              setEditing(record);
              form.setFieldsValue(record);
              setFormOpen(true);
            }}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除栏目？")}
            onConfirm={() => deleteMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              icon={<DeleteOutlined />}
              permission="system:content_category:delete"
            >
              {t("删除")}
            </PermissionButton>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  return (
    <Space direction="vertical" size="middle" className="full-width">
      <CrudToolbar
        actions={[
          {
            key: "create",
            label: t("新增栏目"),
            icon: <PlusOutlined />,
            primary: true,
            permission: "system:content_category:create",
            onClick: () => {
              setEditing(null);
              form.resetFields();
              form.setFieldsValue({ enabled: true, sort_order: 0 });
              setFormOpen(true);
            },
          },
        ]}
      />
      <Space wrap>
        <Input.Search
          allowClear
          placeholder={t("搜索栏目名称、Slug")}
          onSearch={(value) => {
            setPage(1);
            setKeyword(value);
          }}
          className="admin-search-input"
        />
        <Select
          allowClear
          placeholder={t("启用状态")}
          value={enabled}
          onChange={(value) => {
            setPage(1);
            setEnabled(value);
          }}
          options={[
            { value: true, label: t("启用") },
            { value: false, label: t("停用") },
          ]}
          className="admin-filter-select"
        />
      </Space>
      <DataTable<ContentCategoryRecord>
        columns={columns}
        pageSource={categoriesQuery.pageSource}
        dataSource={categoriesQuery.data?.items ?? []}
        loading={categoriesQuery.isFetching}
        pagination={{
          current: page,
          pageSize,
          total: categoriesQuery.data?.total ?? 0,
          onChange: changePage,
        }}
      />

      <Modal
        title={editing ? t("编辑栏目") : t("新增栏目")}
        open={formOpen}
        onCancel={() => setFormOpen(false)}
        onOk={() => form.submit()}
        confirmLoading={saveMutation.isPending}
        width={640}
        destroyOnHidden
      >
        <Form
          form={form}
          layout="vertical"
          onFinish={(values) => saveMutation.mutate(values)}
        >
          <Form.Item
            name="name"
            label={t("栏目名称")}
            rules={[{ required: true }]}
          >
            <Input />
          </Form.Item>
          <Form.Item
            name="slug"
            label="Slug"
            rules={[
              { required: true },
              {
                pattern: /^[a-z0-9-]+$/,
                message: t("仅支持小写字母、数字和短横线"),
              },
            ]}
          >
            <Input placeholder="product-news" />
          </Form.Item>
          <Form.Item name="description" label={t("描述")}>
            <Input.TextArea rows={3} />
          </Form.Item>
          <Form.Item name="sort_order" label={t("排序")}>
            <InputNumber className="full-width" />
          </Form.Item>
          <Form.Item name="enabled" label={t("启用")} valuePropName="checked">
            <Switch />
          </Form.Item>
        </Form>
      </Modal>
    </Space>
  );
}

function ContentArticlesTab({ siteId }: { siteId: number }) {
  const {
    fetchContentCategories,
    fetchContentArticles,
    publishContentArticle,
    archiveContentArticle,
    deleteContentArticle,
  } = contentApi(siteId);
  const {
    page,
    setPage,
    pageSize,
    onChange: changePage,
  } = useServerPagination();
  const [keyword, setKeyword] = useState("");
  const [categoryId, setCategoryId] = useState<number>();
  const [status, setStatus] = useState<string>();
  const [isFeatured, setIsFeatured] = useState<boolean>();
  const navigate = useNavigate();
  const queryClient = useQueryClient();

  const categoriesQuery = useTableQuery(
    ["admin-content-categories", siteId],
    fetchContentCategories,
    { page: 1, page_size: 100 },
  );

  const categoryOptions = useMemo(
    () =>
      (categoriesQuery.data?.items ?? []).map((item) => ({
        value: item.id,
        label: item.name,
      })),
    [categoriesQuery.data?.items],
  );

  const articlesQuery = useTableQuery(
    ["admin-content-articles", siteId],
    fetchContentArticles,
    {
      page,
      page_size: pageSize,
      keyword: keyword || undefined,
      category_id: categoryId,
      status,
      is_featured: isFeatured,
    },
  );

  const publishMutation = useMutation({
    mutationFn: publishContentArticle,
    onSuccess: () => {
      message.success(t("文章已发布"));
      queryClient.invalidateQueries({
        queryKey: ["admin-content-articles", siteId],
      });
    },
  });

  const archiveMutation = useMutation({
    mutationFn: archiveContentArticle,
    onSuccess: () => {
      message.success(t("文章已归档"));
      queryClient.invalidateQueries({
        queryKey: ["admin-content-articles", siteId],
      });
    },
  });

  const deleteMutation = useMutation({
    mutationFn: deleteContentArticle,
    onSuccess: () => {
      message.success(t("文章已删除"));
      queryClient.invalidateQueries({
        queryKey: ["admin-content-articles", siteId],
      });
    },
  });

  const columns: ColumnsType<ContentArticleRecord> = [
    { title: t("标题"), dataIndex: "title", width: 220, ellipsis: true },
    {
      title: t("栏目"),
      dataIndex: "category_id",
      width: 150,
      render: (value) =>
        categoryOptions.find((item) => item.value === value)?.label ?? value,
    },
    { title: "Slug", dataIndex: "slug", width: 180 },
    {
      title: t("状态"),
      dataIndex: "status",
      width: 100,
      render: (value) => {
        const status = statusLabels[value] ?? {
          label: value,
          color: "default",
        };
        return <Tag color={status.color}>{status.label}</Tag>;
      },
    },
    {
      title: t("置顶"),
      dataIndex: "is_featured",
      width: 90,
      render: (value) => <Switch checked={value} disabled />,
    },
    { title: t("发布时间"), dataIndex: "published_at", width: 220 },
    { title: t("更新时间"), dataIndex: "updated_at", width: 220 },
    {
      title: t("操作"),
      key: "actions",
      width: 300,
      render: (_, record) => (
        <Space wrap>
          <PermissionButton
            size="small"
            icon={<EditOutlined />}
            permission="system:content_article:update"
            onClick={() =>
              navigate(
                `/admin/system/content/articles/${record.id}/edit?site_id=${siteId}`,
              )
            }
          >
            {t("编辑")}
          </PermissionButton>
          <PermissionButton
            size="small"
            icon={<SendOutlined />}
            permission="system:content_article:publish"
            disabled={record.status === "published"}
            onClick={() => publishMutation.mutate(record.id)}
          >
            {t("发布")}
          </PermissionButton>
          <PermissionButton
            size="small"
            icon={<StopOutlined />}
            permission="system:content_article:update"
            disabled={record.status === "archived"}
            onClick={() => archiveMutation.mutate(record.id)}
          >
            {t("归档")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除文章？")}
            onConfirm={() => deleteMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              icon={<DeleteOutlined />}
              permission="system:content_article:delete"
            >
              {t("删除")}
            </PermissionButton>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  return (
    <Space direction="vertical" size="middle" className="full-width">
      <CrudToolbar
        actions={[
          {
            key: "create",
            label: t("新增文章"),
            icon: <PlusOutlined />,
            primary: true,
            permission: "system:content_article:create",
            onClick: () =>
              navigate(`/admin/system/content/articles/new?site_id=${siteId}`),
          },
        ]}
      />
      <Space wrap>
        <Input.Search
          allowClear
          placeholder={t("搜索标题、Slug")}
          onSearch={(value) => {
            setPage(1);
            setKeyword(value);
          }}
          className="admin-search-input"
        />
        <Select
          allowClear
          placeholder={t("栏目")}
          value={categoryId}
          onChange={(value) => {
            setPage(1);
            setCategoryId(value);
          }}
          options={categoryOptions}
          className="admin-filter-select"
        />
        <Select
          allowClear
          placeholder={t("状态")}
          value={status}
          onChange={(value) => {
            setPage(1);
            setStatus(value);
          }}
          options={statusOptions}
          className="admin-filter-select"
        />
        <Select
          allowClear
          placeholder={t("置顶")}
          value={isFeatured}
          onChange={(value) => {
            setPage(1);
            setIsFeatured(value);
          }}
          options={[
            { value: true, label: t("置顶") },
            { value: false, label: t("普通") },
          ]}
          className="admin-filter-select"
        />
      </Space>
      <DataTable<ContentArticleRecord>
        columns={columns}
        pageSource={articlesQuery.pageSource}
        dataSource={articlesQuery.data?.items ?? []}
        loading={articlesQuery.isLoading || categoriesQuery.isLoading}
        pagination={{
          current: page,
          pageSize,
          total: articlesQuery.data?.total ?? 0,
          onChange: changePage,
        }}
      />
    </Space>
  );
}

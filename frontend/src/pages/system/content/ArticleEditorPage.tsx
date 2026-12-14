import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  DatePicker,
  Input,
  Select,
  Space,
  Spin,
  Switch,
  message,
} from "antd";
import dayjs from "dayjs";
import { useEffect } from "react";
import { useLocation, useNavigate, useParams } from "react-router-dom";
import {
  type SaveContentArticleParams,
  contentApi,
} from "../../../api/admin/content";
import { Form } from "../../../components/Form";
import { CrudPage } from "../../../components/admin/CrudPage";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { siteFrom, useBlogSites } from "./BlogSitesTab";
import { MarkdownEditor } from "./MarkdownEditor";

type Values = Omit<SaveContentArticleParams, "published_at"> & {
  published_at?: dayjs.Dayjs | null;
};
const statusOptions = [
  { value: "draft", label: t("草稿") },
  { value: "published", label: t("已发布") },
  { value: "archived", label: t("已归档") },
];

export function ArticleEditorPage() {
  const location = useLocation();
  const siteId = siteFrom(new URLSearchParams(location.search));
  return <Editor key={`${location.pathname}:${siteId}`} siteId={siteId} />;
}
function Editor({ siteId }: { siteId: number }) {
  const {
    fetchContentCategories,
    fetchContentArticle,
    createContentArticle,
    updateContentArticle,
  } = contentApi(siteId);
  const sites = useBlogSites();
  const { id } = useParams();
  const editing = id !== undefined;
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const cache = useQueryClient();
  const user = useAuthStore((s) => s.user?.pid);
  const draftKey = ["article-editor", user, pathname, siteId];
  useEffect(() => {
    cache.setQueryDefaults(["article-editor"], {
      gcTime: Number.POSITIVE_INFINITY,
    });
  }, [cache]);
  const categories = useQuery({
    queryKey: ["admin-content-categories", siteId, "all"],
    queryFn: () => fetchContentCategories({ page: 1, page_size: 100 }),
  });
  const record = useQuery({
    queryKey: ["admin-content-article", siteId, id],
    queryFn: () => fetchContentArticle(Number(id)),
    enabled: editing,
  });
  const [form] = Form.useForm<Values>();
  function close() {
    cache.removeQueries({ queryKey: draftKey, exact: true });
    navigate(`/admin/system/content?tab=articles&site_id=${siteId}`, {
      replace: true,
      state: { closedTab: pathname },
    });
  }
  const save = useMutation({
    mutationFn: (values: Values) => {
      const payload = {
        ...values,
        published_at: values.published_at?.toISOString() ?? null,
      };
      return editing
        ? updateContentArticle(Number(id), payload)
        : createContentArticle(payload);
    },
    onSuccess: async () => {
      message.success(t("文章已保存"));
      await Promise.all([
        cache.invalidateQueries({
          queryKey: ["admin-content-articles", siteId],
        }),
        cache.invalidateQueries({
          queryKey: ["admin-content-article", siteId, id],
        }),
      ]);
      close();
    },
  });
  if (categories.isLoading || (editing && record.isLoading)) return <Spin />;
  if (categories.isError || (editing && !record.data))
    return (
      <Alert
        type="error"
        message={t("加载失败")}
        action={
          <Button
            onClick={() => {
              void categories.refetch();
              if (editing) void record.refetch();
            }}
          >
            {t("重试")}
          </Button>
        }
      />
    );
  const categoryOptions = (categories.data?.items ?? []).map((v) => ({
    value: v.id,
    label: v.name,
  }));
  const article = record.data;
  const defaults = article
    ? {
        ...article,
        published_at: article.published_at ? dayjs(article.published_at) : null,
      }
    : {
        status: "draft",
        is_featured: false,
        category_id: categoryOptions[0]?.value,
      };
  return (
    <CrudPage
      title={editing ? t("编辑文章") : t("新增文章")}
      extra={sites.data?.find((s) => s.id === siteId)?.name}
      breadcrumb={[t("内容管理"), editing ? t("编辑文章") : t("新增文章")]}
    >
      <Form
        form={form}
        layout="vertical"
        initialValues={cache.getQueryData<Values>(draftKey) ?? defaults}
        onValuesChange={(_, all) => cache.setQueryData(draftKey, all)}
        onFinish={(values) => save.mutate(values)}
      >
        <Form.Item name="title" label={t("标题")} rules={[{ required: true }]}>
          <Input />
        </Form.Item>
        <Form.Item
          name="content"
          label={`${t("正文")} · Markdown`}
          rules={[{ required: true, whitespace: true }]}
        >
          <MarkdownEditor />
        </Form.Item>
        <div className="article-metadata">
          <Form.Item
            name="category_id"
            label={t("栏目")}
            rules={[{ required: true }]}
          >
            <Select options={categoryOptions} />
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
            <Input placeholder="release-notes" />
          </Form.Item>
        </div>
        <Form.Item name="summary" label={t("摘要")}>
          <Input.TextArea rows={3} />
        </Form.Item>
        <Form.Item name="cover_image_url" label={t("封面 URL")}>
          <Input />
        </Form.Item>
        <Space wrap>
          <Form.Item
            name="status"
            label={t("状态")}
            rules={[{ required: true }]}
          >
            <Select options={statusOptions} className="admin-filter-select" />
          </Form.Item>
          <Form.Item name="published_at" label={t("发布时间")}>
            <DatePicker showTime className="admin-filter-select" />
          </Form.Item>
          <Form.Item
            name="is_featured"
            label={t("置顶")}
            valuePropName="checked"
          >
            <Switch />
          </Form.Item>
        </Space>
        <Form.Item name="seo_title" label={t("SEO 标题")}>
          <Input />
        </Form.Item>
        <Form.Item name="seo_description" label={t("SEO 描述")}>
          <Input.TextArea rows={3} />
        </Form.Item>
        <Space>
          <Button type="primary" htmlType="submit" loading={save.isPending}>
            {t("保存")}
          </Button>
          <Button disabled={save.isPending} onClick={close}>
            {t("取消")}
          </Button>
        </Space>
      </Form>
    </CrudPage>
  );
}

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Alert, Button, Input, Select, Space, Tag, message } from "antd";
import type { ColumnsType } from "antd/es/table";
import { useState } from "react";
import {
  type BlogComment,
  type BlogCommentState,
  contentApi,
} from "../../../api/admin/content";
import { DataTable } from "../../../components/admin/DataTable";
import { useTableQuery } from "../../../components/admin/useTableQuery";
import { locale, t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";

const states = {
  pending: { label: t("待审核"), color: "gold" },
  approved: { label: t("已批准"), color: "green" },
  rejected: { label: t("已拒绝"), color: "red" },
};

export function BlogCommentsTab({ siteId }: { siteId: number }) {
  const { fetchBlogComments, reviewBlogComment } = contentApi(siteId);
  const commentsKey = ["admin-blog-comments", siteId];
  const cache = useQueryClient();
  const canReview = useAuthStore((auth) =>
    auth.hasPermission("system:content_article:publish"),
  );
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [state, setState] = useState<BlogCommentState | undefined>("pending");
  const [keyword, setKeyword] = useState("");
  const params = {
    page,
    page_size: pageSize,
    state,
    keyword: keyword || undefined,
  };
  const comments = useTableQuery(commentsKey, fetchBlogComments, params);
  const review = useMutation({
    mutationFn: reviewBlogComment,
    onSuccess: (_, { state: decision }) => {
      message.success(
        decision === "approved" ? t("评论已批准") : t("评论已拒绝"),
      );
    },
    onSettled: () => cache.invalidateQueries({ queryKey: commentsKey }),
  });
  const columns: ColumnsType<BlogComment> = [
    {
      title: t("文章标题"),
      dataIndex: "article_title",
      width: 200,
      render: (title: string) => (
        <span style={{ overflowWrap: "anywhere" }}>{title}</span>
      ),
    },
    {
      title: t("留言人"),
      dataIndex: "author",
      width: 120,
      render: (author: string) => (
        <span style={{ overflowWrap: "anywhere" }}>{author}</span>
      ),
    },
    {
      title: t("留言内容"),
      dataIndex: "body",
      width: 340,
      render: (body: string) => (
        <span style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
          {body}
        </span>
      ),
    },
    {
      title: t("状态"),
      dataIndex: "state",
      width: 100,
      render: (value: BlogCommentState) => (
        <Tag color={states[value].color}>{states[value].label}</Tag>
      ),
    },
    {
      title: t("留言时间"),
      dataIndex: "created_at",
      width: 180,
      render: (value: string) => new Date(value).toLocaleString(locale),
    },
  ];
  if (canReview) {
    columns.push({
      title: t("操作"),
      key: "actions",
      width: 140,
      render: (_, row) =>
        row.state === "pending" && (
          <Space>
            <Button
              size="small"
              type="primary"
              disabled={review.isPending}
              onClick={() => review.mutate({ id: row.id, state: "approved" })}
            >
              {t("批准")}
            </Button>
            <Button
              size="small"
              danger
              disabled={review.isPending}
              onClick={() => review.mutate({ id: row.id, state: "rejected" })}
            >
              {t("拒绝")}
            </Button>
          </Space>
        ),
    });
  }
  return (
    <Space direction="vertical" size="middle" style={{ width: "100%" }}>
      <Space wrap>
        <Select<BlogCommentState>
          allowClear
          placeholder={t("全部状态")}
          aria-label={t("审核状态")}
          value={state}
          options={Object.entries(states).map(([value, item]) => ({
            value,
            label: item.label,
          }))}
          className="admin-filter-select"
          onChange={(value) => {
            setState(value);
            setPage(1);
          }}
        />
        <Input.Search
          allowClear
          placeholder={t("搜索文章标题、留言人或内容")}
          aria-label={t("搜索文章标题、留言人或内容")}
          onSearch={(text) => {
            setKeyword(text.trim());
            setPage(1);
          }}
        />
      </Space>
      {comments.isError ? (
        <Alert
          type="error"
          showIcon
          message={t("无法加载评论")}
          action={
            <Button onClick={() => comments.refetch()}>{t("重试")}</Button>
          }
        />
      ) : (
        <DataTable<BlogComment>
          columns={columns}
          pageSource={comments.pageSource}
          dataSource={comments.data?.items ?? []}
          scroll={{ x: 1080 }}
          loading={comments.isFetching}
          pagination={{
            current: comments.data?.page ?? page,
            pageSize,
            total: comments.data?.total ?? 0,
            onChange: (next, size) => {
              setPage(size === pageSize ? next : 1);
              setPageSize(size);
            },
          }}
        />
      )}
    </Space>
  );
}

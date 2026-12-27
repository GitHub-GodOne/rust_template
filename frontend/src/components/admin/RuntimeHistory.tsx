import { HistoryOutlined, ReloadOutlined } from "@ant-design/icons";
import { useQuery } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Drawer,
  Empty,
  Input,
  List,
  Pagination,
  Select,
  Space,
  Tag,
  Typography,
} from "antd";
import { useState } from "react";
import { type RuntimeModule, fetchRuntimeHistory } from "../../api/admin/logs";
import { t } from "../../i18n";

export function RuntimeHistory({ source }: { source: RuntimeModule }) {
  const [open, setOpen] = useState(false);
  const [page, setPage] = useState(1);
  const [level, setLevel] = useState("");
  const [keyword, setKeyword] = useState("");
  const size = 15;
  const title = source === "ddns" ? t("同步记录") : t("连接日志");
  const query = useQuery({
    queryKey: ["runtime-history", source, keyword, level, page],
    enabled: open,
    queryFn: () =>
      fetchRuntimeHistory(source, { page, page_size: size, keyword, level }),
    refetchInterval: open && page === 1 ? 15000 : false,
    refetchOnMount: "always",
  });
  const levels = [
    { label: t("全部级别"), value: "" },
    { label: t("信息"), value: "info" },
    { label: t("警告"), value: "warn" },
    { label: t("错误"), value: "error" },
  ];
  return (
    <>
      <Button icon={<HistoryOutlined />} onClick={() => setOpen(true)}>
        {title}
      </Button>
      <Drawer
        title={title}
        width="min(640px,100vw)"
        open={open}
        onClose={() => setOpen(false)}
        extra={
          <Button
            type="text"
            icon={<ReloadOutlined spin={query.isFetching} />}
            aria-label={t("刷新")}
            onClick={() => void query.refetch()}
          />
        }
        footer={
          <Pagination
            size="small"
            showSizeChanger={false}
            showQuickJumper
            current={page}
            pageSize={size}
            total={query.data?.total ?? 0}
            onChange={setPage}
          />
        }
      >
        <Space.Compact block>
          <Select
            style={{ minWidth: 110 }}
            options={levels}
            value={level}
            onChange={(value) => {
              setLevel(value);
              setPage(1);
            }}
          />
          <Input.Search
            allowClear
            placeholder={t("搜索地址、名称、错误或流水号")}
            onSearch={(value) => {
              setKeyword(value.trim());
              setPage(1);
            }}
          />
        </Space.Compact>
        {query.isError ? (
          <Alert type="error" showIcon message={t("加载失败")} />
        ) : (
          <List
            loading={query.isLoading}
            locale={{
              emptyText: (
                <Empty
                  image={Empty.PRESENTED_IMAGE_SIMPLE}
                  description={t("暂无运行记录")}
                />
              ),
            }}
            dataSource={query.data?.items ?? []}
            rowKey="id"
            renderItem={(item) => (
              <List.Item>
                <div style={{ minWidth: 0, overflowWrap: "anywhere" }}>
                  <Tag
                    color={
                      item.level === "error"
                        ? "red"
                        : item.level === "warn"
                          ? "orange"
                          : "blue"
                    }
                  >
                    {levels.find((l) => l.value === item.level)?.label ??
                      item.level}
                  </Tag>
                  <Typography.Text
                    type="secondary"
                    style={{ fontVariantNumeric: "tabular-nums" }}
                  >
                    {new Date(item.created_at).toLocaleString()}
                  </Typography.Text>
                  <div style={{ marginBlock: 6 }}>{item.message}</div>
                  {item.error_message && (
                    <div>
                      <Typography.Text type="danger">
                        {item.error_message}
                      </Typography.Text>
                    </div>
                  )}
                  {item.trace_id && (
                    <Typography.Text
                      type="secondary"
                      style={{ fontSize: 12 }}
                      copyable={{ text: item.trace_id }}
                    >
                      {t("流水号")} {item.trace_id}
                    </Typography.Text>
                  )}
                </div>
              </List.Item>
            )}
          />
        )}
      </Drawer>
    </>
  );
}

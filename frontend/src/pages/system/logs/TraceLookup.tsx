import { useQuery } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Descriptions,
  Drawer,
  Input,
  Space,
  Typography,
} from "antd";
import { useEffect, useState } from "react";
import { type LogRecord, fetchLogs } from "../../../api/admin/logs";
import { t } from "../../../i18n";
import { findDesktopTrace, traceId } from "./desktopTrace";

type LocalResult = Awaited<ReturnType<typeof findDesktopTrace>>;

export function TraceLookup({
  initial,
  onClose,
  onDetail,
}: {
  initial: string;
  onClose: () => void;
  onDetail: (log: LogRecord) => void;
}) {
  const [input, setInput] = useState(initial);
  const [id, setId] = useState(traceId(initial));
  const [invalid, setInvalid] = useState(false);
  const [file, setFile] = useState<File>();
  const [local, setLocal] = useState<{
    result?: LocalResult;
    failed?: boolean;
  }>();
  const server = useQuery({
    queryKey: ["admin-logs", "trace", id],
    queryFn: () => fetchLogs({ trace_id: id, keyword: id, page_size: 100 }),
    enabled: Boolean(id),
    retry: false,
  });
  useEffect(() => {
    setLocal(undefined);
    if (!id || !file) return;
    const controller = new AbortController();
    findDesktopTrace(file, id, controller.signal).then(
      (result) => {
        if (!controller.signal.aborted) setLocal({ result });
      },
      () => {
        if (!controller.signal.aborted) setLocal({ failed: true });
      },
    );
    return () => controller.abort();
  }, [file, id]);
  const logs =
    server.data?.items.filter((r) => r.trace_id?.toLowerCase() === id) ?? [];
  const record = local?.result;
  return (
    <Drawer open onClose={onClose} title={t("流水号排查")} width={620}>
      <Space direction="vertical" size="middle" style={{ width: "100%" }}>
        <Input.Search
          aria-label={t("全局流水号")}
          placeholder={t("粘贴全局流水号")}
          value={input}
          onChange={(e) => {
            setInput(e.target.value);
            setInvalid(false);
          }}
          status={invalid ? "error" : undefined}
          enterButton={t("查询")}
          onSearch={() => {
            const next = traceId(input);
            setInvalid(!next);
            setId(next);
            if (next && next === id) void server.refetch();
          }}
        />
        {invalid && (
          <Alert type="warning" message={t("请输入完整的 UUID 流水号")} />
        )}
        {id && <Typography.Text copyable>{id}</Typography.Text>}
        <Typography.Title level={5}>{t("日志中心记录")}</Typography.Title>
        {id &&
          (server.isFetching ? (
            t("查询中…")
          ) : server.isError ? (
            <Alert
              type="error"
              message={t("日志中心查询失败，可重试或查看本机日志")}
            />
          ) : logs.length ? (
            logs.map((r) => (
              <div key={r.id}>
                <Button type="link" onClick={() => onDetail(r)}>
                  {r.log_type === "desktop" ? t("桌面诊断") : t("服务端记录")} ·{" "}
                  {r.action}
                </Button>
                <div>
                  {r.created_at}　{r.module}　{r.message}
                </div>
                {r.error_message && <div>{r.error_message}</div>}
              </div>
            ))
          ) : (
            <Typography.Text type="secondary">
              {t("日志中心没有匹配记录，可继续检索桌面本机日志。")}
            </Typography.Text>
          ))}
        <Typography.Title level={5}>{t("桌面本机日志")}</Typography.Title>
        <Typography.Text>
          {t("选择错误弹窗所列的 JSONL 文件，浏览器只在本机读取。")}
        </Typography.Text>
        <input
          aria-label={t("桌面本机日志")}
          type="file"
          accept=".jsonl,application/x-ndjson"
          onChange={(e) => setFile(e.target.files?.[0])}
        />
        {file &&
          id &&
          (!local
            ? t("查询中…")
            : local.failed
              ? t("文件读取失败")
              : !record
                ? t("该文件中没有匹配的流水号")
                : null)}
        {record && (
          <Descriptions
            size="small"
            column={1}
            bordered
            items={[
              { key: "system", label: t("系统名称"), children: record.system },
              {
                key: "operation",
                label: t("操作"),
                children: record.operation,
              },
              { key: "time", label: t("发生时间"), children: record.time },
              { key: "code", label: t("提示代码"), children: record.code },
              {
                key: "service",
                label: t("服务"),
                children: record.service ?? "—",
              },
              {
                key: "status",
                label: t("HTTP 状态"),
                children: record.status ?? "—",
              },
              ...(record.network
                ? [
                    {
                      key: "network",
                      label: t("连接诊断"),
                      children: record.network,
                    },
                  ]
                : []),
            ]}
          />
        )}
        {((record?.code === "NETWORK_ERROR" && !record.status) ||
          logs.some(
            (r) =>
              r.log_type === "desktop" &&
              r.message === "NETWORK_ERROR" &&
              !r.status,
          )) && (
          <Alert
            showIcon
            type="info"
            message={t(
              "桌面端未收到 HTTP 响应。请先核对连接配置中的服务地址、端口是否监听，再检查代理、TLS 和同一时间的服务端日志。",
            )}
          />
        )}
      </Space>
    </Drawer>
  );
}

import {
  CheckCircleFilled,
  CloseCircleFilled,
  CloudSyncOutlined,
  ReloadOutlined,
  SendOutlined,
  WifiOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Card,
  Col,
  Descriptions,
  Empty,
  Input,
  Row,
  Space,
  Tag,
  Typography,
  message,
} from "antd";
import { useState } from "react";
import {
  type DdnsRecordAction,
  type DdnsSyncTrigger,
  fetchDdnsStatus,
  syncDdnsNow,
} from "../../../api/admin/ddns";
import { PageHeader } from "../../../components/admin/PageHeader";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { RuntimeHistory } from "../../../components/admin/RuntimeHistory";
import { useAuthStore } from "../../../stores/auth";
import { reportError } from "../../../utils/diagnostics";
import { isValidManualIpv6 } from "./ipv6";
import "./ddns.css";
import { Link } from "react-router-dom";
import { t } from "../../../i18n";

const sourceLabels: Record<string, string> = {
  auto: t("自动"),
  interface: t("本机网卡"),
  url: t("外部查询"),
  manual: t("手动指定"),
};

const triggerLabels: Record<DdnsSyncTrigger, string> = {
  schedule: t("定时检测"),
  manual: t("手动同步"),
  manual_address: t("手动指定地址"),
};

const actionTags: Record<DdnsRecordAction, { color: string; label: string }> = {
  created: { color: "green", label: t("已创建") },
  updated: { color: "blue", label: t("已更新") },
  unchanged: { color: "default", label: t("无变化") },
  failed: { color: "red", label: t("失败") },
};

function formatTime(value?: string | null) {
  return value ? new Date(value).toLocaleString() : "-";
}

export function DdnsPage() {
  const [manualAddress, setManualAddress] = useState("");
  const queryClient = useQueryClient();
  const canEdit = useAuthStore((state) =>
    state.hasPermission("system:ddns:update"),
  );

  const statusQuery = useQuery({
    queryKey: ["admin-ddns-status"],
    queryFn: fetchDdnsStatus,
    refetchInterval: 30_000,
  });
  const syncMutation = useMutation({
    mutationFn: (ipv6?: string) => syncDdnsNow(ipv6),
    onSuccess: (status, ipv6) => {
      queryClient.setQueryData(["admin-ddns-status"], status);
      if (status.last_error) {
        message.warning(t("同步完成，但有域名更新失败"));
        return;
      }
      message.success(
        ipv6 ? t("已将 {0} 同步到域名", ipv6) : t("已同步到 Cloudflare"),
      );
      if (ipv6) setManualAddress("");
    },
    onError: (error) => reportError(error.message || t("同步失败"), error),
  });

  const status = statusQuery.data;
  const ready = Boolean(status?.enabled && status.configured);
  const manualValid = isValidManualIpv6(manualAddress);

  return (
    <div className="ddns-page">
      <PageHeader
        title={t("IPv6 动态解析")}
        subtitle={t("自动把本机的公网 IPv6 更新到 Cloudflare AAAA 记录")}
        breadcrumb={[t("系统管理"), t("IPv6 动态解析")]}
        icon={<WifiOutlined />}
        extra={
          <Space wrap>
            <RuntimeHistory source="ddns" />
            <Link to="/admin/system/settings?tab=cloudflare&panel=ipv6">
              {t("解析配置")}
            </Link>
          </Space>
        }
      />
      <Row gutter={[16, 16]}>
        <Col span={24}>
          <Space direction="vertical" size={16} className="full-width">
            <Card
              className="admin-card"
              title={t("运行状态")}
              extra={
                <Space size={8}>
                  <Button
                    icon={<ReloadOutlined spin={statusQuery.isFetching} />}
                    onClick={() => statusQuery.refetch()}
                    aria-label={t("刷新状态")}
                  />
                  <PermissionButton
                    type="primary"
                    icon={<CloudSyncOutlined />}
                    permission="system:ddns:update"
                    loading={syncMutation.isPending && !syncMutation.variables}
                    disabled={!ready}
                    onClick={() => syncMutation.mutate(undefined)}
                  >
                    {t("立即同步")}
                  </PermissionButton>
                </Space>
              }
            >
              {status ? (
                <Space
                  direction="vertical"
                  size="middle"
                  className="full-width"
                >
                  {!status.enabled && (
                    <Alert
                      type="info"
                      showIcon
                      message={t("IPv6 动态解析未启用")}
                      description={t(
                        "配置 Cloudflare 认证和域名后打开「启用」并保存，系统会按检测间隔自动更新解析。",
                      )}
                    />
                  )}
                  {status.enabled && !status.configured && (
                    <Alert
                      type="warning"
                      showIcon
                      message={t(
                        "配置不完整：需要 API Token、至少一个域名；手动指定模式还需要填写地址",
                      )}
                    />
                  )}
                  {status.last_error && (
                    <Alert
                      type="error"
                      showIcon
                      message={t("最近一次同步失败")}
                      description={status.last_error}
                    />
                  )}
                  <Descriptions
                    column={1}
                    size="small"
                    bordered
                    className="ddns-status"
                  >
                    <Descriptions.Item label={t("状态")}>
                      {status.enabled ? (
                        <Tag color="green">{t("已启用")}</Tag>
                      ) : (
                        <Tag>{t("未启用")}</Tag>
                      )}
                    </Descriptions.Item>
                    <Descriptions.Item label={t("检测到的 IPv6")}>
                      <Typography.Text copyable={Boolean(status.current_ipv6)}>
                        {status.current_ipv6 ?? t("尚未检测")}
                      </Typography.Text>
                    </Descriptions.Item>
                    <Descriptions.Item label={t("已同步 IPv6")}>
                      {status.last_synced_ipv6 ? (
                        <Space size={6} wrap>
                          <Typography.Text copyable>
                            {status.last_synced_ipv6}
                          </Typography.Text>
                          {status.last_sync_trigger && (
                            <Tag>{triggerLabels[status.last_sync_trigger]}</Tag>
                          )}
                        </Space>
                      ) : (
                        "-"
                      )}
                    </Descriptions.Item>
                    <Descriptions.Item label={t("获取方式")}>
                      {sourceLabels[status.source] ?? status.source}
                      {status.interface_name
                        ? `（${status.interface_name}）`
                        : ""}
                    </Descriptions.Item>
                    <Descriptions.Item label={t("检测间隔")}>
                      {t("{0} 秒", status.interval_seconds)}
                    </Descriptions.Item>
                    <Descriptions.Item label={t("上次检测")}>
                      {formatTime(status.last_checked_at)}
                    </Descriptions.Item>
                    <Descriptions.Item label={t("上次同步")}>
                      {formatTime(status.last_synced_at)}
                    </Descriptions.Item>
                  </Descriptions>
                  <div>
                    <Typography.Text strong>{t("域名记录")}</Typography.Text>
                    {status.record_names.length === 0 ? (
                      <Empty
                        image={Empty.PRESENTED_IMAGE_SIMPLE}
                        description={t("尚未配置域名")}
                      />
                    ) : (
                      <ul className="ddns-record-list">
                        {status.record_names.map((name) => {
                          const record = status.records.find(
                            (item) => item.name === name,
                          );
                          const tag = record ? actionTags[record.action] : null;
                          return (
                            <li key={name}>
                              <span
                                className="ddns-record-icon"
                                aria-hidden="true"
                              >
                                {record?.action === "failed" ? (
                                  <CloseCircleFilled className="ddns-error" />
                                ) : (
                                  <CheckCircleFilled
                                    className={record ? "ddns-ok" : "ddns-idle"}
                                  />
                                )}
                              </span>
                              <span className="ddns-record-main">
                                <Typography.Text strong>{name}</Typography.Text>
                                <Typography.Text
                                  type={
                                    record?.action === "failed"
                                      ? "danger"
                                      : "secondary"
                                  }
                                  className="ddns-record-detail"
                                >
                                  {record?.message ??
                                    (record?.content
                                      ? `AAAA → ${record.content}`
                                      : t("等待首次同步"))}
                                </Typography.Text>
                              </span>
                              {tag && <Tag color={tag.color}>{tag.label}</Tag>}
                            </li>
                          );
                        })}
                      </ul>
                    )}
                  </div>
                </Space>
              ) : (
                <Empty
                  description={
                    statusQuery.isLoading ? t("加载中") : t("暂无状态")
                  }
                />
              )}
            </Card>
            {canEdit && (
              <Card className="admin-card" title={t("手动同步指定地址")}>
                <Space direction="vertical" size="small" className="full-width">
                  <Space.Compact className="full-width">
                    <Input
                      allowClear
                      value={manualAddress}
                      status={manualAddress && !manualValid ? "error" : ""}
                      placeholder={t("例如 2409:8a1e:1234::1")}
                      onChange={(event) => setManualAddress(event.target.value)}
                      onPressEnter={() =>
                        manualValid &&
                        ready &&
                        syncMutation.mutate(manualAddress.trim())
                      }
                    />
                    <Button
                      type="primary"
                      icon={<SendOutlined />}
                      disabled={!manualValid || !status?.enabled}
                      loading={
                        syncMutation.isPending &&
                        Boolean(syncMutation.variables)
                      }
                      onClick={() => syncMutation.mutate(manualAddress.trim())}
                    >
                      {t("同步此地址")}
                    </Button>
                  </Space.Compact>
                  <Typography.Text type="secondary" className="ddns-hint">
                    {status?.source === "manual"
                      ? t(
                          "这是一次性同步；要长期使用某个地址，请在系统设置的「解析配置」中修改手动地址。",
                        )
                      : t(
                          "这是一次性同步，下一次自动检测到不同地址时会被覆盖；要长期固定，请把获取方式改为「手动指定固定地址」。",
                        )}
                  </Typography.Text>
                </Space>
              </Card>
            )}
          </Space>
        </Col>
      </Row>
    </div>
  );
}

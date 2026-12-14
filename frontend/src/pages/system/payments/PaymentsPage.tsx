import { useTableQuery } from "../../../components/admin/useTableQuery";
import {
  CheckCircleOutlined,
  CloudDownloadOutlined,
  CreditCardOutlined,
  DeleteOutlined,
  EditOutlined,
  PlusOutlined,
  StopOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Button,
  Descriptions,
  Drawer,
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
import { useState } from "react";
import {
  type CreatePaymentOrderParams,
  type PaymentCallbackRecord,
  type PaymentChannelRecord,
  type PaymentOrderDetailRecord,
  type PaymentOrderRecord,
  type PaymentRefundRecord,
  type SavePaymentChannelParams,
  approvePaymentRefund,
  cancelPaymentOrder,
  createPaymentChannel,
  createPaymentOrder,
  createPaymentRefund,
  deletePaymentChannel,
  exportPaymentOrders,
  fetchPaymentCallbacks,
  fetchPaymentChannels,
  fetchPaymentOrder,
  fetchPaymentOrders,
  fetchPaymentRefunds,
  markPaymentOrderPaid,
  markPaymentRefundSucceeded,
  rejectPaymentRefund,
  updatePaymentChannel,
} from "../../../api/admin/payments";
import { Form } from "../../../components/Form";
import { CrudPage } from "../../../components/admin/CrudPage";
import { CrudToolbar } from "../../../components/admin/CrudToolbar";
import { DataTable } from "../../../components/admin/DataTable";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { useServerPagination } from "../../../components/admin/useServerPagination";
import { t } from "../../../i18n";
import type { ExportFormat } from "../../../utils/tableExport/workbook";

const providerOptions = [
  { value: "yipay", label: t("易支付") },
  { value: "paypal", label: "PayPal" },
  { value: "stripe", label: "Stripe" },
  { value: "alipay", label: t("支付宝") },
  { value: "wechat_pay", label: t("微信支付") },
  { value: "tokenpay", label: "TokenPay" },
  { value: "bepusdt", label: "BEpusdt" },
  { value: "epusdt", label: "epusdt" },
  { value: "okpay", label: "OKPay" },
];

const paymentStatusOptions = [
  { value: "pending", label: t("待支付") },
  { value: "paying", label: t("支付中") },
  { value: "paid", label: t("已支付") },
  { value: "failed", label: t("失败") },
  { value: "cancelled", label: t("已取消") },
  { value: "expired", label: t("已过期") },
  { value: "refunding", label: t("退款中") },
  { value: "refunded", label: t("已退款") },
];

const refundStatusOptions = [
  { value: "pending", label: t("待审核") },
  { value: "approved", label: t("已通过") },
  { value: "processing", label: t("处理中") },
  { value: "succeeded", label: t("已成功") },
  { value: "failed", label: t("失败") },
  { value: "rejected", label: t("已拒绝") },
];

const statusColor: Record<string, string> = {
  pending: "blue",
  paying: "geekblue",
  paid: "green",
  failed: "red",
  cancelled: "default",
  expired: "orange",
  refunding: "purple",
  refunded: "cyan",
  approved: "green",
  processing: "geekblue",
  succeeded: "green",
  rejected: "red",
};

function labelOf(options: { value: string; label: string }[], value: string) {
  return options.find((item) => item.value === value)?.label ?? value;
}

function trimOptional(value?: string | null) {
  const trimmed = value?.trim();
  return trimmed ? trimmed : null;
}

function toChannelPayload(
  values: SavePaymentChannelParams,
): SavePaymentChannelParams {
  return {
    ...values,
    currency: trimOptional(values.currency) ?? "CNY",
    config: values.config || "{}",
    secret_config: trimOptional(values.secret_config),
    notify_url: trimOptional(values.notify_url),
    return_url: trimOptional(values.return_url),
    description: trimOptional(values.description),
  };
}

function toOrderPayload(
  values: CreatePaymentOrderParams,
): CreatePaymentOrderParams {
  return {
    ...values,
    channel_id: values.channel_id ?? null,
    provider: trimOptional(values.provider),
    currency: trimOptional(values.currency),
    merchant_order_no: trimOptional(values.merchant_order_no),
    body: trimOptional(values.body),
    expired_at: trimOptional(values.expired_at),
    client_ip: trimOptional(values.client_ip),
    payer_id: trimOptional(values.payer_id),
    metadata: trimOptional(values.metadata),
  };
}

export function PaymentsPage() {
  const {
    page: orderPage,
    setPage: setOrderPage,
    pageSize: orderPageSize,
    onChange: changeOrderPage,
  } = useServerPagination();
  const {
    page: channelPage,
    setPage: setChannelPage,
    pageSize: channelPageSize,
    onChange: changeChannelPage,
  } = useServerPagination();
  const {
    page: refundPage,
    setPage: setRefundPage,
    pageSize: refundPageSize,
    onChange: changeRefundPage,
  } = useServerPagination();
  const {
    page: callbackPage,
    setPage: setCallbackPage,
    pageSize: callbackPageSize,
    onChange: changeCallbackPage,
  } = useServerPagination();
  const [orderKeyword, setOrderKeyword] = useState("");
  const [orderStatus, setOrderStatus] = useState<string>();
  const [orderProvider, setOrderProvider] = useState<string>();
  const [channelKeyword, setChannelKeyword] = useState("");
  const [channelProvider, setChannelProvider] = useState<string>();
  const [refundStatus, setRefundStatus] = useState<string>();
  const [callbackProvider, setCallbackProvider] = useState<string>();
  const [editingChannel, setEditingChannel] =
    useState<PaymentChannelRecord | null>(null);
  const [channelOpen, setChannelOpen] = useState(false);
  const [orderOpen, setOrderOpen] = useState(false);
  const [refundOpen, setRefundOpen] = useState<PaymentOrderRecord | null>(null);
  const [paidOpen, setPaidOpen] = useState<PaymentOrderRecord | null>(null);
  const [detailId, setDetailId] = useState<number | null>(null);
  const [callbackDetail, setCallbackDetail] =
    useState<PaymentCallbackRecord | null>(null);
  const [channelForm] = Form.useForm<SavePaymentChannelParams>();
  const [orderForm] = Form.useForm<CreatePaymentOrderParams>();
  const [paidForm] = Form.useForm<{
    trade_no?: string;
    payer_id?: string;
    payload?: string;
  }>();
  const [refundForm] = Form.useForm<{ amount: string; reason?: string }>();
  const queryClient = useQueryClient();

  const channelsQuery = useTableQuery(
    ["admin-payment-channels"],
    fetchPaymentChannels,
    {
      page: channelPage,
      page_size: channelPageSize,
      keyword: channelKeyword || undefined,
      provider: channelProvider,
    },
  );
  const ordersQuery = useTableQuery(
    ["admin-payment-orders"],
    fetchPaymentOrders,
    {
      page: orderPage,
      page_size: orderPageSize,
      keyword: orderKeyword || undefined,
      status: orderStatus,
      provider: orderProvider,
    },
  );
  const exportOrdersMutation = useMutation({
    mutationFn: (format: ExportFormat) =>
      exportPaymentOrders(
        {
          keyword: orderKeyword || undefined,
          status: orderStatus,
          provider: orderProvider,
        },
        format,
      ),
    onSuccess: (count) => message.success(t("已导出 {0} 条", count)),
  });
  const refundsQuery = useTableQuery(
    ["admin-payment-refunds"],
    fetchPaymentRefunds,
    {
      page: refundPage,
      page_size: refundPageSize,
      status: refundStatus,
    },
  );
  const callbacksQuery = useTableQuery(
    ["admin-payment-callbacks"],
    fetchPaymentCallbacks,
    {
      page: callbackPage,
      page_size: callbackPageSize,
      provider: callbackProvider,
    },
  );
  const detailQuery = useQuery({
    queryKey: ["admin-payment-order", detailId],
    queryFn: () => fetchPaymentOrder(detailId as number),
    enabled: Boolean(detailId),
  });

  const invalidate = () => {
    queryClient.invalidateQueries({ queryKey: ["admin-payment-channels"] });
    queryClient.invalidateQueries({ queryKey: ["admin-payment-orders"] });
    queryClient.invalidateQueries({ queryKey: ["admin-payment-refunds"] });
    queryClient.invalidateQueries({ queryKey: ["admin-payment-callbacks"] });
    queryClient.invalidateQueries({ queryKey: ["admin-payment-order"] });
  };

  const createChannelMutation = useMutation({
    mutationFn: createPaymentChannel,
    onSuccess: () => {
      message.success(t("支付通道已创建"));
      setChannelOpen(false);
      channelForm.resetFields();
      invalidate();
    },
  });
  const updateChannelMutation = useMutation({
    mutationFn: ({
      id,
      payload,
    }: { id: number; payload: SavePaymentChannelParams }) =>
      updatePaymentChannel(id, payload),
    onSuccess: () => {
      message.success(t("支付通道已更新"));
      setChannelOpen(false);
      setEditingChannel(null);
      channelForm.resetFields();
      invalidate();
    },
  });
  const deleteChannelMutation = useMutation({
    mutationFn: deletePaymentChannel,
    onSuccess: () => {
      message.success(t("支付通道已删除"));
      invalidate();
    },
  });
  const createOrderMutation = useMutation({
    mutationFn: createPaymentOrder,
    onSuccess: () => {
      message.success(t("支付订单已创建"));
      setOrderOpen(false);
      orderForm.resetFields();
      invalidate();
    },
  });
  const markPaidMutation = useMutation({
    mutationFn: ({
      id,
      payload,
    }: {
      id: number;
      payload: {
        trade_no?: string | null;
        payer_id?: string | null;
        payload?: string | null;
      };
    }) => markPaymentOrderPaid(id, payload),
    onSuccess: () => {
      message.success(t("订单已标记为已支付"));
      setPaidOpen(null);
      paidForm.resetFields();
      invalidate();
    },
  });
  const cancelOrderMutation = useMutation({
    mutationFn: cancelPaymentOrder,
    onSuccess: () => {
      message.success(t("订单已取消"));
      invalidate();
    },
  });
  const createRefundMutation = useMutation({
    mutationFn: ({
      id,
      payload,
    }: { id: number; payload: { amount: string; reason?: string | null } }) =>
      createPaymentRefund(id, payload),
    onSuccess: () => {
      message.success(t("退款申请已创建"));
      setRefundOpen(null);
      refundForm.resetFields();
      invalidate();
    },
  });
  const approveRefundMutation = useMutation({
    mutationFn: approvePaymentRefund,
    onSuccess: () => {
      message.success(t("退款已通过"));
      invalidate();
    },
  });
  const rejectRefundMutation = useMutation({
    mutationFn: rejectPaymentRefund,
    onSuccess: () => {
      message.success(t("退款已拒绝"));
      invalidate();
    },
  });
  const markRefundSucceededMutation = useMutation({
    mutationFn: markPaymentRefundSucceeded,
    onSuccess: () => {
      message.success(t("退款已标记成功"));
      invalidate();
    },
  });

  const openChannelEditor = (record?: PaymentChannelRecord) => {
    setEditingChannel(record ?? null);
    channelForm.resetFields();
    channelForm.setFieldsValue(
      record ?? {
        provider: "yipay",
        currency: "CNY",
        config: "{}",
        enabled: true,
        sort_order: 0,
      },
    );
    setChannelOpen(true);
  };

  const orderColumns: ColumnsType<PaymentOrderRecord> = [
    { title: t("订单号"), dataIndex: "order_no", width: 190 },
    { title: t("商户订单号"), dataIndex: "merchant_order_no", width: 160 },
    { title: t("标题"), dataIndex: "subject", width: 180 },
    {
      title: t("金额"),
      key: "amount",
      width: 120,
      render: (_, record) => `${record.amount} ${record.currency}`,
    },
    {
      title: t("通道"),
      dataIndex: "provider",
      width: 120,
      render: (value) => labelOf(providerOptions, value),
    },
    {
      title: t("状态"),
      dataIndex: "status",
      width: 110,
      render: (value) => (
        <Tag color={statusColor[value] ?? "default"}>
          {labelOf(paymentStatusOptions, value)}
        </Tag>
      ),
    },
    { title: t("支付时间"), dataIndex: "paid_at", width: 220 },
    { title: t("创建时间"), dataIndex: "created_at", width: 220 },
    {
      title: t("操作"),
      key: "actions",
      width: 320,
      fixed: "right",
      render: (_, record) => (
        <Space>
          <Button size="small" onClick={() => setDetailId(record.id)}>
            {t("详情")}
          </Button>
          <PermissionButton
            size="small"
            icon={<CheckCircleOutlined />}
            permission="system:payment_order:action"
            onClick={() => setPaidOpen(record)}
          >
            {t("标记支付")}
          </PermissionButton>
          <Popconfirm
            title={t("确认取消订单？")}
            onConfirm={() => cancelOrderMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              icon={<StopOutlined />}
              permission="system:payment_order:action"
            >
              {t("取消")}
            </PermissionButton>
          </Popconfirm>
          <PermissionButton
            size="small"
            permission="system:payment_refund:create"
            onClick={() => setRefundOpen(record)}
          >
            {t("退款")}
          </PermissionButton>
        </Space>
      ),
    },
  ];

  const channelColumns: ColumnsType<PaymentChannelRecord> = [
    { title: t("名称"), dataIndex: "name", width: 180 },
    { title: t("编码"), dataIndex: "channel_code", width: 180 },
    {
      title: "Provider",
      dataIndex: "provider",
      width: 120,
      render: (value) => labelOf(providerOptions, value),
    },
    { title: t("币种"), dataIndex: "currency", width: 90 },
    {
      title: t("启用"),
      dataIndex: "enabled",
      width: 90,
      render: (value) => (
        <Tag color={value ? "green" : "default"}>
          {value ? t("启用") : t("停用")}
        </Tag>
      ),
    },
    { title: t("排序"), dataIndex: "sort_order", width: 90 },
    { title: t("更新时间"), dataIndex: "updated_at", width: 220 },
    {
      title: t("操作"),
      key: "actions",
      width: 180,
      fixed: "right",
      render: (_, record) => (
        <Space>
          <PermissionButton
            size="small"
            icon={<EditOutlined />}
            permission="system:payment_channel:update"
            onClick={() => openChannelEditor(record)}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除支付通道？")}
            onConfirm={() => deleteChannelMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              icon={<DeleteOutlined />}
              permission="system:payment_channel:delete"
            >
              {t("删除")}
            </PermissionButton>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  const refundColumns: ColumnsType<PaymentRefundRecord> = [
    { title: t("退款号"), dataIndex: "refund_no", width: 190 },
    { title: t("订单 ID"), dataIndex: "payment_order_id", width: 100 },
    { title: t("金额"), dataIndex: "amount", width: 100 },
    {
      title: t("状态"),
      dataIndex: "status",
      width: 110,
      render: (value) => (
        <Tag color={statusColor[value] ?? "default"}>
          {labelOf(refundStatusOptions, value)}
        </Tag>
      ),
    },
    { title: t("申请人"), dataIndex: "requested_by", width: 100 },
    { title: t("审核人"), dataIndex: "reviewed_by", width: 100 },
    { title: t("创建时间"), dataIndex: "created_at", width: 220 },
    {
      title: t("操作"),
      key: "actions",
      width: 260,
      fixed: "right",
      render: (_, record) => (
        <Space>
          <PermissionButton
            size="small"
            permission="system:payment_refund:review"
            onClick={() => approveRefundMutation.mutate(record.id)}
          >
            {t("通过")}
          </PermissionButton>
          <PermissionButton
            size="small"
            danger
            permission="system:payment_refund:review"
            onClick={() => rejectRefundMutation.mutate(record.id)}
          >
            {t("拒绝")}
          </PermissionButton>
          <PermissionButton
            size="small"
            permission="system:payment_refund:review"
            onClick={() => markRefundSucceededMutation.mutate(record.id)}
          >
            {t("标记成功")}
          </PermissionButton>
        </Space>
      ),
    },
  ];

  const callbackColumns: ColumnsType<PaymentCallbackRecord> = [
    { title: "Provider", dataIndex: "provider", width: 120 },
    { title: t("事件"), dataIndex: "event_type", width: 140 },
    { title: t("订单 ID"), dataIndex: "payment_order_id", width: 100 },
    {
      title: t("已验证"),
      dataIndex: "verified",
      width: 90,
      render: (value) => (
        <Tag color={value ? "green" : "orange"}>
          {value ? t("是") : t("否")}
        </Tag>
      ),
    },
    {
      title: t("已处理"),
      dataIndex: "processed",
      width: 90,
      render: (value) => (
        <Tag color={value ? "green" : "orange"}>
          {value ? t("是") : t("否")}
        </Tag>
      ),
    },
    { title: t("错误"), dataIndex: "error_message", width: 220 },
    { title: t("创建时间"), dataIndex: "created_at", width: 220 },
    {
      title: t("操作"),
      key: "actions",
      width: 100,
      fixed: "right",
      render: (_, record) => (
        <Button size="small" onClick={() => setCallbackDetail(record)}>
          {t("详情")}
        </Button>
      ),
    },
  ];

  const detail = detailQuery.data;

  return (
    <CrudPage
      title={t("支付管理")}
      subtitle={t("统一管理支付通道、订单、回调审计和退款流程")}
      breadcrumb={[t("系统管理"), t("支付管理")]}
      icon={<CreditCardOutlined />}
    >
      <Tabs
        items={[
          {
            key: "orders",
            label: t("支付订单"),
            children: (
              <Space direction="vertical" size="middle" className="full-width">
                <Space wrap>
                  <Input.Search
                    allowClear
                    placeholder={t("搜索订单号、标题")}
                    onSearch={(value) => {
                      setOrderPage(1);
                      setOrderKeyword(value);
                    }}
                    className="admin-search-input"
                  />
                  <Select
                    allowClear
                    placeholder="Provider"
                    value={orderProvider}
                    onChange={(value) => {
                      setOrderPage(1);
                      setOrderProvider(value);
                    }}
                    options={providerOptions}
                    className="admin-filter-select"
                  />
                  <Select
                    allowClear
                    placeholder={t("状态")}
                    value={orderStatus}
                    onChange={(value) => {
                      setOrderPage(1);
                      setOrderStatus(value);
                    }}
                    options={paymentStatusOptions}
                    className="admin-filter-select"
                  />
                  <CrudToolbar
                    actions={[
                      {
                        key: "create",
                        label: t("创建测试订单"),
                        icon: <PlusOutlined />,
                        primary: true,
                        permission: "system:payment_order:create",
                        onClick: () => {
                          orderForm.resetFields();
                          orderForm.setFieldsValue({
                            provider: "yipay",
                            currency: "CNY",
                          });
                          setOrderOpen(true);
                        },
                      },
                      {
                        key: "export",
                        label: exportOrdersMutation.isPending
                          ? t("导出中...")
                          : t("导出"),
                        icon: <CloudDownloadOutlined />,
                        permission: "system:payment_order:export",
                        disabled: exportOrdersMutation.isPending,
                        onClick: () => exportOrdersMutation.mutate("xlsx"),
                      },
                    ]}
                  />
                </Space>
                <DataTable<PaymentOrderRecord>
                  exportPermission="system:payment_order:export"
                  onExport={exportOrdersMutation.mutateAsync}
                  onExportAll={(format) => exportPaymentOrders({}, format)}
                  columns={orderColumns}
                  pageSource={ordersQuery.pageSource}
                  dataSource={ordersQuery.data?.items ?? []}
                  loading={ordersQuery.isFetching}
                  pagination={{
                    current: orderPage,
                    pageSize: orderPageSize,
                    total: ordersQuery.data?.total ?? 0,
                    onChange: changeOrderPage,
                  }}
                />
              </Space>
            ),
          },
          {
            key: "channels",
            label: t("支付通道"),
            children: (
              <Space direction="vertical" size="middle" className="full-width">
                <Space wrap>
                  <Input.Search
                    allowClear
                    placeholder={t("搜索通道名称或编码")}
                    onSearch={(value) => {
                      setChannelPage(1);
                      setChannelKeyword(value);
                    }}
                    className="admin-search-input"
                  />
                  <Select
                    allowClear
                    placeholder="Provider"
                    value={channelProvider}
                    onChange={(value) => {
                      setChannelPage(1);
                      setChannelProvider(value);
                    }}
                    options={providerOptions}
                    className="admin-filter-select"
                  />
                  <CrudToolbar
                    actions={[
                      {
                        key: "create",
                        label: t("新增通道"),
                        icon: <PlusOutlined />,
                        primary: true,
                        permission: "system:payment_channel:create",
                        onClick: () => openChannelEditor(),
                      },
                    ]}
                  />
                </Space>
                <DataTable<PaymentChannelRecord>
                  columns={channelColumns}
                  pageSource={channelsQuery.pageSource}
                  dataSource={channelsQuery.data?.items ?? []}
                  loading={channelsQuery.isFetching}
                  pagination={{
                    current: channelPage,
                    pageSize: channelPageSize,
                    total: channelsQuery.data?.total ?? 0,
                    onChange: changeChannelPage,
                  }}
                />
              </Space>
            ),
          },
          {
            key: "refunds",
            label: t("退款记录"),
            children: (
              <Space direction="vertical" size="middle" className="full-width">
                <Select
                  allowClear
                  placeholder={t("退款状态")}
                  value={refundStatus}
                  onChange={(value) => {
                    setRefundPage(1);
                    setRefundStatus(value);
                  }}
                  options={refundStatusOptions}
                  className="admin-filter-select"
                />
                <DataTable<PaymentRefundRecord>
                  columns={refundColumns}
                  pageSource={refundsQuery.pageSource}
                  dataSource={refundsQuery.data?.items ?? []}
                  loading={refundsQuery.isFetching}
                  pagination={{
                    current: refundPage,
                    pageSize: refundPageSize,
                    total: refundsQuery.data?.total ?? 0,
                    onChange: changeRefundPage,
                  }}
                />
              </Space>
            ),
          },
          {
            key: "callbacks",
            label: t("回调记录"),
            children: (
              <Space direction="vertical" size="middle" className="full-width">
                <Select
                  allowClear
                  placeholder="Provider"
                  value={callbackProvider}
                  onChange={(value) => {
                    setCallbackPage(1);
                    setCallbackProvider(value);
                  }}
                  options={providerOptions}
                  className="admin-filter-select"
                />
                <DataTable<PaymentCallbackRecord>
                  columns={callbackColumns}
                  pageSource={callbacksQuery.pageSource}
                  dataSource={callbacksQuery.data?.items ?? []}
                  loading={callbacksQuery.isFetching}
                  pagination={{
                    current: callbackPage,
                    pageSize: callbackPageSize,
                    total: callbacksQuery.data?.total ?? 0,
                    onChange: changeCallbackPage,
                  }}
                />
              </Space>
            ),
          },
        ]}
      />

      <Modal
        title={editingChannel ? t("编辑支付通道") : t("新增支付通道")}
        open={channelOpen}
        onCancel={() => setChannelOpen(false)}
        onOk={() => channelForm.submit()}
        confirmLoading={
          createChannelMutation.isPending || updateChannelMutation.isPending
        }
        width={760}
      >
        <Form
          form={channelForm}
          layout="vertical"
          onFinish={(values) => {
            const payload = toChannelPayload(values);
            if (editingChannel) {
              updateChannelMutation.mutate({ id: editingChannel.id, payload });
            } else {
              createChannelMutation.mutate(payload);
            }
          }}
        >
          <Space className="full-width" align="start" wrap>
            <Form.Item
              name="name"
              label={t("名称")}
              rules={[{ required: true }]}
            >
              <Input />
            </Form.Item>
            <Form.Item
              name="channel_code"
              label={t("编码")}
              rules={[{ required: true }]}
            >
              <Input />
            </Form.Item>
            <Form.Item
              name="provider"
              label="Provider"
              rules={[{ required: true }]}
            >
              <Select
                options={providerOptions}
                className="admin-filter-select"
              />
            </Form.Item>
            <Form.Item name="currency" label={t("币种")}>
              <Input placeholder="CNY" />
            </Form.Item>
          </Space>
          <Form.Item
            name="config"
            label={t("公开配置 JSON")}
            rules={[{ required: true }]}
          >
            <Input.TextArea rows={4} placeholder='{"gateway":"https://..."}' />
          </Form.Item>
          <Form.Item name="secret_config" label={t("密钥配置 JSON")}>
            <Input.TextArea rows={3} placeholder='{"secret":"******"}' />
          </Form.Item>
          <Space className="full-width" align="start" wrap>
            <Form.Item name="notify_url" label={t("通知地址")}>
              <Input />
            </Form.Item>
            <Form.Item name="return_url" label={t("返回地址")}>
              <Input />
            </Form.Item>
            <Form.Item name="sort_order" label={t("排序")}>
              <InputNumber />
            </Form.Item>
            <Form.Item name="enabled" label={t("启用")} valuePropName="checked">
              <Switch />
            </Form.Item>
          </Space>
          <Form.Item name="description" label={t("说明")}>
            <Input.TextArea rows={2} />
          </Form.Item>
        </Form>
      </Modal>

      <Modal
        title={t("创建测试支付订单")}
        open={orderOpen}
        onCancel={() => setOrderOpen(false)}
        onOk={() => orderForm.submit()}
        confirmLoading={createOrderMutation.isPending}
        width={720}
      >
        <Form
          form={orderForm}
          layout="vertical"
          onFinish={(values) =>
            createOrderMutation.mutate(toOrderPayload(values))
          }
        >
          <Form.Item
            name="subject"
            label={t("标题")}
            rules={[{ required: true }]}
          >
            <Input />
          </Form.Item>
          <Space className="full-width" align="start" wrap>
            <Form.Item
              name="amount"
              label={t("金额")}
              rules={[{ required: true }]}
            >
              <Input placeholder="99.00" />
            </Form.Item>
            <Form.Item name="currency" label={t("币种")}>
              <Input placeholder="CNY" />
            </Form.Item>
            <Form.Item name="provider" label="Provider">
              <Select
                options={providerOptions}
                className="admin-filter-select"
              />
            </Form.Item>
            <Form.Item name="channel_id" label={t("通道 ID")}>
              <InputNumber min={1} />
            </Form.Item>
          </Space>
          <Form.Item name="merchant_order_no" label={t("商户订单号")}>
            <Input />
          </Form.Item>
          <Form.Item name="body" label={t("描述")}>
            <Input.TextArea rows={2} />
          </Form.Item>
          <Form.Item name="expired_at" label={t("过期时间 RFC3339")}>
            <Input placeholder="2026-05-28T12:00:00+08:00" />
          </Form.Item>
          <Form.Item name="metadata" label={t("扩展数据 JSON")}>
            <Input.TextArea rows={3} placeholder='{"source":"admin"}' />
          </Form.Item>
        </Form>
      </Modal>

      <Modal
        title={t("标记订单已支付")}
        open={Boolean(paidOpen)}
        onCancel={() => setPaidOpen(null)}
        onOk={() => paidForm.submit()}
        confirmLoading={markPaidMutation.isPending}
      >
        <Form
          form={paidForm}
          layout="vertical"
          onFinish={(values) => {
            if (paidOpen) {
              markPaidMutation.mutate({
                id: paidOpen.id,
                payload: {
                  trade_no: trimOptional(values.trade_no),
                  payer_id: trimOptional(values.payer_id),
                  payload: trimOptional(values.payload),
                },
              });
            }
          }}
        >
          <Form.Item name="trade_no" label={t("三方流水号")}>
            <Input />
          </Form.Item>
          <Form.Item name="payer_id" label={t("付款方 ID")}>
            <Input />
          </Form.Item>
          <Form.Item name="payload" label={t("回调载荷 JSON")}>
            <Input.TextArea rows={3} placeholder='{"manual":true}' />
          </Form.Item>
        </Form>
      </Modal>

      <Modal
        title={t("创建退款申请")}
        open={Boolean(refundOpen)}
        onCancel={() => setRefundOpen(null)}
        onOk={() => refundForm.submit()}
        confirmLoading={createRefundMutation.isPending}
      >
        <Form
          form={refundForm}
          layout="vertical"
          onFinish={(values) => {
            if (refundOpen) {
              createRefundMutation.mutate({
                id: refundOpen.id,
                payload: {
                  amount: values.amount,
                  reason: trimOptional(values.reason),
                },
              });
            }
          }}
        >
          <Form.Item
            name="amount"
            label={t("退款金额")}
            rules={[{ required: true }]}
          >
            <Input placeholder={refundOpen?.amount} />
          </Form.Item>
          <Form.Item name="reason" label={t("退款原因")}>
            <Input.TextArea rows={3} />
          </Form.Item>
        </Form>
      </Modal>

      <Drawer
        title={t("支付订单详情")}
        open={Boolean(detailId)}
        onClose={() => setDetailId(null)}
        width={760}
      >
        {detail && <OrderDetail detail={detail} />}
      </Drawer>

      <Drawer
        title={t("回调详情")}
        open={Boolean(callbackDetail)}
        onClose={() => setCallbackDetail(null)}
        width={680}
      >
        {callbackDetail && (
          <Space direction="vertical" size="middle" className="full-width">
            <Descriptions bordered size="small" column={2}>
              <Descriptions.Item label="Provider">
                {callbackDetail.provider}
              </Descriptions.Item>
              <Descriptions.Item label={t("事件")}>
                {callbackDetail.event_type}
              </Descriptions.Item>
              <Descriptions.Item label={t("订单 ID")}>
                {callbackDetail.payment_order_id ?? "-"}
              </Descriptions.Item>
              <Descriptions.Item label={t("流水号")}>
                {callbackDetail.trade_no ?? "-"}
              </Descriptions.Item>
              <Descriptions.Item label={t("已验证")}>
                {callbackDetail.verified ? t("是") : t("否")}
              </Descriptions.Item>
              <Descriptions.Item label={t("已处理")}>
                {callbackDetail.processed ? t("是") : t("否")}
              </Descriptions.Item>
              <Descriptions.Item label={t("错误")} span={2}>
                {callbackDetail.error_message ?? "-"}
              </Descriptions.Item>
            </Descriptions>
            <Input.TextArea value={callbackDetail.payload} rows={10} readOnly />
          </Space>
        )}
      </Drawer>
    </CrudPage>
  );
}

function OrderDetail({ detail }: { detail: PaymentOrderDetailRecord }) {
  return (
    <Space direction="vertical" size="large" className="full-width">
      <Descriptions bordered size="small" column={2}>
        <Descriptions.Item label={t("订单号")}>
          {detail.order_no}
        </Descriptions.Item>
        <Descriptions.Item label={t("状态")}>
          <Tag color={statusColor[detail.status] ?? "default"}>
            {labelOf(paymentStatusOptions, detail.status)}
          </Tag>
        </Descriptions.Item>
        <Descriptions.Item label={t("标题")} span={2}>
          {detail.subject}
        </Descriptions.Item>
        <Descriptions.Item label={t("金额")}>
          {detail.amount} {detail.currency}
        </Descriptions.Item>
        <Descriptions.Item label="Provider">
          {labelOf(providerOptions, detail.provider)}
        </Descriptions.Item>
        <Descriptions.Item label={t("通道")}>
          {detail.channel?.name ?? detail.channel_id ?? "-"}
        </Descriptions.Item>
        <Descriptions.Item label={t("商户订单号")}>
          {detail.merchant_order_no ?? "-"}
        </Descriptions.Item>
        <Descriptions.Item label={t("三方流水号")}>
          {detail.trade_no ?? "-"}
        </Descriptions.Item>
        <Descriptions.Item label={t("支付时间")}>
          {detail.paid_at ?? "-"}
        </Descriptions.Item>
        <Descriptions.Item label={t("描述")} span={2}>
          {detail.body ?? "-"}
        </Descriptions.Item>
      </Descriptions>
      <div>
        <h3>{t("退款记录")}</h3>
        <Space direction="vertical" className="full-width">
          {detail.refunds.map((refund) => (
            <span key={refund.id}>
              {refund.refund_no} · {refund.amount} ·{" "}
              {labelOf(refundStatusOptions, refund.status)}
            </span>
          ))}
        </Space>
      </div>
      <div>
        <h3>{t("回调记录")}</h3>
        <Space direction="vertical" className="full-width">
          {detail.callbacks.map((callback) => (
            <span key={callback.id}>
              {callback.event_type} · {callback.provider} ·{" "}
              {callback.created_at}
            </span>
          ))}
        </Space>
      </div>
    </Space>
  );
}

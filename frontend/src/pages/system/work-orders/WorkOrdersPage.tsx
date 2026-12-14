import { useTableQuery } from "../../../components/admin/useTableQuery";
import {
  CloudDownloadOutlined,
  CommentOutlined,
  DeleteOutlined,
  EditOutlined,
  PlusOutlined,
  ProfileOutlined,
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
  Tag,
  Timeline,
  message,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import { useState } from "react";
import {
  type SaveWorkOrderParams,
  type WorkOrderDetailRecord,
  type WorkOrderRecord,
  addWorkOrderAttachment,
  assignWorkOrder,
  createWorkOrder,
  createWorkOrderComment,
  deleteWorkOrder,
  deleteWorkOrderAttachment,
  exportWorkOrders,
  fetchWorkOrder,
  fetchWorkOrders,
  transitionWorkOrder,
  updateWorkOrder,
} from "../../../api/admin/workOrders";
import { Form } from "../../../components/Form";
import { CrudPage } from "../../../components/admin/CrudPage";
import { CrudToolbar } from "../../../components/admin/CrudToolbar";
import { DataTable } from "../../../components/admin/DataTable";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { useServerPagination } from "../../../components/admin/useServerPagination";
import { t } from "../../../i18n";
import type { ExportFormat } from "../../../utils/tableExport/workbook";

const statusOptions = [
  { value: "open", label: t("待处理") },
  { value: "assigned", label: t("已分配") },
  { value: "in_progress", label: t("处理中") },
  { value: "pending", label: t("挂起") },
  { value: "resolved", label: t("已解决") },
  { value: "closed", label: t("已关闭") },
  { value: "cancelled", label: t("已取消") },
];

const priorityOptions = [
  { value: "low", label: t("低") },
  { value: "normal", label: t("普通") },
  { value: "high", label: t("高") },
  { value: "urgent", label: t("紧急") },
];

const statusColor: Record<string, string> = {
  open: "blue",
  assigned: "cyan",
  in_progress: "geekblue",
  pending: "orange",
  resolved: "green",
  closed: "default",
  cancelled: "red",
};

const priorityColor: Record<string, string> = {
  low: "default",
  normal: "blue",
  high: "orange",
  urgent: "red",
};

function labelOf(options: { value: string; label: string }[], value: string) {
  return options.find((item) => item.value === value)?.label ?? value;
}

function toPayload(values: SaveWorkOrderParams): SaveWorkOrderParams {
  const attachmentIds = values.attachment_file_ids
    ?.map((value) => Number(value))
    .filter((value) => Number.isInteger(value) && value > 0);

  return {
    ...values,
    assignee_id: values.assignee_id ?? null,
    attachment_file_ids: attachmentIds?.length ? attachmentIds : null,
  };
}

export function WorkOrdersPage() {
  const {
    page,
    setPage,
    pageSize,
    onChange: changePage,
  } = useServerPagination();
  const [keyword, setKeyword] = useState("");
  const [status, setStatus] = useState<string>();
  const [priority, setPriority] = useState<string>();
  const [editing, setEditing] = useState<WorkOrderRecord | null>(null);
  const [detailId, setDetailId] = useState<number | null>(null);
  const [open, setOpen] = useState(false);
  const [form] = Form.useForm<SaveWorkOrderParams>();
  const [commentForm] = Form.useForm<{ body: string }>();
  const [transitionForm] = Form.useForm<{ status: string; comment?: string }>();
  const [assignForm] = Form.useForm<{ assignee_id: number; note?: string }>();
  const [attachmentForm] = Form.useForm<{
    upload_file_id: number;
    description?: string;
  }>();
  const queryClient = useQueryClient();

  const workOrdersQuery = useTableQuery(["admin-work-orders"], fetchWorkOrders, {
    page,
    page_size: pageSize,
    keyword: keyword || undefined,
    status,
    priority,
  });
  const detailQuery = useQuery({
    queryKey: ["admin-work-order", detailId],
    queryFn: () => fetchWorkOrder(detailId as number),
    enabled: Boolean(detailId),
  });

  const invalidate = () => {
    queryClient.invalidateQueries({ queryKey: ["admin-work-orders"] });
    queryClient.invalidateQueries({ queryKey: ["admin-work-order"] });
  };
  const exportMutation = useMutation({
    mutationFn: (format: ExportFormat) =>
      exportWorkOrders(
        { keyword: keyword || undefined, status, priority },
        format,
      ),
    onSuccess: (count) => message.success(t("已导出 {0} 条", count)),
  });
  const createMutation = useMutation({
    mutationFn: createWorkOrder,
    onSuccess: () => {
      message.success(t("工单已创建"));
      setOpen(false);
      form.resetFields();
      invalidate();
    },
  });
  const updateMutation = useMutation({
    mutationFn: ({
      id,
      payload,
    }: { id: number; payload: SaveWorkOrderParams }) =>
      updateWorkOrder(id, payload),
    onSuccess: () => {
      message.success(t("工单已更新"));
      setOpen(false);
      setEditing(null);
      form.resetFields();
      invalidate();
    },
  });
  const deleteMutation = useMutation({
    mutationFn: deleteWorkOrder,
    onSuccess: () => {
      message.success(t("工单已删除"));
      invalidate();
    },
  });
  const transitionMutation = useMutation({
    mutationFn: ({
      id,
      payload,
    }: {
      id: number;
      payload: { status: string; comment?: string };
    }) => transitionWorkOrder(id, payload),
    onSuccess: () => {
      message.success(t("状态已更新"));
      transitionForm.resetFields();
      invalidate();
    },
  });
  const commentMutation = useMutation({
    mutationFn: ({ id, body }: { id: number; body: string }) =>
      createWorkOrderComment(id, { body }),
    onSuccess: () => {
      message.success(t("评论已添加"));
      commentForm.resetFields();
      invalidate();
    },
  });
  const assignMutation = useMutation({
    mutationFn: ({
      id,
      payload,
    }: {
      id: number;
      payload: { assignee_id: number; note?: string };
    }) => assignWorkOrder(id, payload),
    onSuccess: () => {
      message.success(t("工单已分配"));
      assignForm.resetFields();
      invalidate();
    },
  });
  const addAttachmentMutation = useMutation({
    mutationFn: ({
      id,
      payload,
    }: {
      id: number;
      payload: { upload_file_id: number; description?: string };
    }) => addWorkOrderAttachment(id, payload),
    onSuccess: () => {
      message.success(t("附件已绑定"));
      attachmentForm.resetFields();
      invalidate();
    },
  });
  const deleteAttachmentMutation = useMutation({
    mutationFn: ({ id, attachmentId }: { id: number; attachmentId: number }) =>
      deleteWorkOrderAttachment(id, attachmentId),
    onSuccess: () => {
      message.success(t("附件引用已移除"));
      invalidate();
    },
  });

  const openEditor = (record?: WorkOrderRecord) => {
    setEditing(record ?? null);
    form.resetFields();
    form.setFieldsValue(
      record ?? {
        priority: "normal",
        category: "technical",
      },
    );
    setOpen(true);
  };

  const columns: ColumnsType<WorkOrderRecord> = [
    { title: t("编号"), dataIndex: "order_no", width: 190 },
    { title: t("标题"), dataIndex: "title", width: 240 },
    {
      title: t("状态"),
      dataIndex: "status",
      width: 110,
      render: (value) => (
        <Tag color={statusColor[value] ?? "default"}>
          {labelOf(statusOptions, value)}
        </Tag>
      ),
    },
    {
      title: t("优先级"),
      dataIndex: "priority",
      width: 100,
      render: (value) => (
        <Tag color={priorityColor[value] ?? "default"}>
          {labelOf(priorityOptions, value)}
        </Tag>
      ),
    },
    { title: t("分类"), dataIndex: "category", width: 120 },
    { title: t("创建人"), dataIndex: "creator_id", width: 100 },
    { title: t("负责人"), dataIndex: "assignee_id", width: 100 },
    { title: t("截止时间"), dataIndex: "due_at", width: 220 },
    { title: t("创建时间"), dataIndex: "created_at", width: 220 },
    {
      title: t("操作"),
      key: "actions",
      width: 260,
      fixed: "right",
      render: (_, record) => (
        <Space>
          <Button size="small" onClick={() => setDetailId(record.id)}>
            {t("详情")}
          </Button>
          <PermissionButton
            size="small"
            icon={<EditOutlined />}
            permission="system:work_order:update"
            onClick={() => openEditor(record)}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除工单？")}
            onConfirm={() => deleteMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              icon={<DeleteOutlined />}
              permission="system:work_order:delete"
            >
              {t("删除")}
            </PermissionButton>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  const detail = detailQuery.data;

  return (
    <CrudPage
      title={t("工单管理")}
      subtitle={t("统一处理问题反馈、任务分派、状态流转和附件记录")}
      breadcrumb={[t("系统管理"), t("工单管理")]}
      icon={<ProfileOutlined />}
      toolbar={
        <Space wrap>
          <Input.Search
            allowClear
            placeholder={t("搜索编号、标题或描述")}
            onSearch={(value) => {
              setPage(1);
              setKeyword(value);
            }}
            className="admin-search-input"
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
            placeholder={t("优先级")}
            value={priority}
            onChange={(value) => {
              setPage(1);
              setPriority(value);
            }}
            options={priorityOptions}
            className="admin-filter-select"
          />
          <CrudToolbar
            actions={[
              {
                key: "create",
                label: t("新增工单"),
                icon: <PlusOutlined />,
                primary: true,
                permission: "system:work_order:create",
                onClick: () => openEditor(),
              },
              {
                key: "export",
                label: exportMutation.isPending ? t("导出中...") : t("导出"),
                icon: <CloudDownloadOutlined />,
                permission: "system:work_order:export",
                disabled: exportMutation.isPending,
                onClick: () => exportMutation.mutate("xlsx"),
              },
            ]}
          />
        </Space>
      }
    >
      <DataTable<WorkOrderRecord>
        exportPermission="system:work_order:export"
        onExport={exportMutation.mutateAsync}
        onExportAll={(format) => exportWorkOrders({}, format)}
        columns={columns}
        pageSource={workOrdersQuery.pageSource}
        dataSource={workOrdersQuery.data?.items ?? []}
        loading={workOrdersQuery.isFetching}
        pagination={{
          current: page,
          pageSize,
          total: workOrdersQuery.data?.total ?? 0,
          onChange: changePage,
        }}
      />
      <Modal
        title={editing ? t("编辑工单") : t("新增工单")}
        open={open}
        onCancel={() => setOpen(false)}
        onOk={() => form.submit()}
        confirmLoading={createMutation.isPending || updateMutation.isPending}
        width={720}
      >
        <Form
          catalogPage="work-orders"
          operation={editing ? "Update" : "Create"}
          form={form}
          layout="vertical"
          onFinish={(values) => {
            const payload = toPayload(values);
            if (editing) {
              updateMutation.mutate({ id: editing.id, payload });
            } else {
              createMutation.mutate(payload);
            }
          }}
        >
          <Form.Item
            name="title"
            label={t("标题")}
            rules={[{ required: true }]}
          >
            <Input />
          </Form.Item>
          <Form.Item
            name="description"
            label={t("描述")}
            rules={[{ required: true }]}
          >
            <Input.TextArea rows={4} />
          </Form.Item>
          <Space className="full-width" align="start" wrap>
            <Form.Item name="category" label={t("分类")}>
              <Select
                options={[
                  { value: "technical", label: t("技术") },
                  { value: "billing", label: t("计费") },
                  { value: "account", label: t("账号") },
                  { value: "other", label: t("其他") },
                ]}
                className="admin-filter-select"
              />
            </Form.Item>
            <Form.Item name="priority" label={t("优先级")}>
              <Select
                options={priorityOptions}
                className="admin-filter-select"
              />
            </Form.Item>
            <Form.Item name="assignee_id" label={t("负责人 ID")}>
              <InputNumber min={1} />
            </Form.Item>
          </Space>
          <Form.Item name="due_at" label={t("截止时间 RFC3339")}>
            <Input placeholder="2026-05-28T12:00:00+08:00" />
          </Form.Item>
          <Form.Item name="metadata" label={t("扩展数据 JSON")}>
            <Input.TextArea rows={3} placeholder='{"source":"admin"}' />
          </Form.Item>
          <Form.Item name="attachment_file_ids" label={t("附件素材 ID")}>
            <Select
              mode="tags"
              tokenSeparators={[","]}
              placeholder={t("输入素材 ID")}
            />
          </Form.Item>
        </Form>
      </Modal>
      <Drawer
        title={t("工单详情")}
        open={Boolean(detailId)}
        onClose={() => setDetailId(null)}
        width={760}
      >
        {detail && <DetailContent detail={detail} />}
        {detail && (
          <Space direction="vertical" size="middle" className="full-width">
            <Form
              form={transitionForm}
              layout="inline"
              onFinish={(values) =>
                transitionMutation.mutate({ id: detail.id, payload: values })
              }
            >
              <Form.Item name="status" rules={[{ required: true }]}>
                <Select
                  placeholder={t("新状态")}
                  options={statusOptions}
                  style={{ width: 140 }}
                />
              </Form.Item>
              <Form.Item name="comment">
                <Input placeholder={t("流转备注")} />
              </Form.Item>
              <PermissionButton
                htmlType="submit"
                permission="system:work_order:transition"
                loading={transitionMutation.isPending}
              >
                {t("流转")}
              </PermissionButton>
            </Form>
            <Form
              form={assignForm}
              layout="inline"
              onFinish={(values) =>
                assignMutation.mutate({ id: detail.id, payload: values })
              }
            >
              <Form.Item name="assignee_id" rules={[{ required: true }]}>
                <InputNumber min={1} placeholder={t("负责人 ID")} />
              </Form.Item>
              <Form.Item name="note">
                <Input placeholder={t("分配备注")} />
              </Form.Item>
              <PermissionButton
                htmlType="submit"
                permission="system:work_order:assign"
                loading={assignMutation.isPending}
              >
                {t("分配")}
              </PermissionButton>
            </Form>
            <Form
              form={attachmentForm}
              layout="inline"
              onFinish={(values) =>
                addAttachmentMutation.mutate({ id: detail.id, payload: values })
              }
            >
              <Form.Item name="upload_file_id" rules={[{ required: true }]}>
                <InputNumber min={1} placeholder={t("素材 ID")} />
              </Form.Item>
              <Form.Item name="description">
                <Input placeholder={t("附件说明")} />
              </Form.Item>
              <PermissionButton
                htmlType="submit"
                permission="system:work_order:attachment"
                loading={addAttachmentMutation.isPending}
              >
                {t("绑定附件")}
              </PermissionButton>
            </Form>
            <Form
              form={commentForm}
              layout="vertical"
              onFinish={({ body }) =>
                commentMutation.mutate({ id: detail.id, body })
              }
            >
              <Form.Item name="body" rules={[{ required: true }]}>
                <Input.TextArea rows={3} placeholder={t("添加评论")} />
              </Form.Item>
              <PermissionButton
                htmlType="submit"
                icon={<CommentOutlined />}
                permission="system:work_order:comment"
                loading={commentMutation.isPending}
              >
                {t("添加评论")}
              </PermissionButton>
            </Form>
            <div>
              <h3>{t("附件")}</h3>
              <Space direction="vertical" className="full-width">
                {detail.attachments.map((attachment) => (
                  <Space key={attachment.id}>
                    <span>
                      #{attachment.upload_file_id}{" "}
                      {attachment.original_name ?? "-"}
                    </span>
                    {attachment.url && <a href={attachment.url}>{t("打开")}</a>}
                    <Popconfirm
                      title={t("确认移除附件引用？")}
                      onConfirm={() =>
                        deleteAttachmentMutation.mutate({
                          id: detail.id,
                          attachmentId: attachment.id,
                        })
                      }
                    >
                      <PermissionButton
                        size="small"
                        danger
                        permission="system:work_order:attachment"
                      >
                        {t("移除")}
                      </PermissionButton>
                    </Popconfirm>
                  </Space>
                ))}
              </Space>
            </div>
          </Space>
        )}
      </Drawer>
    </CrudPage>
  );
}

function DetailContent({ detail }: { detail: WorkOrderDetailRecord }) {
  return (
    <Space direction="vertical" size="large" className="full-width">
      <Descriptions bordered size="small" column={2}>
        <Descriptions.Item label={t("编号")}>
          {detail.order_no}
        </Descriptions.Item>
        <Descriptions.Item label={t("状态")}>
          <Tag color={statusColor[detail.status] ?? "default"}>
            {labelOf(statusOptions, detail.status)}
          </Tag>
        </Descriptions.Item>
        <Descriptions.Item label={t("标题")} span={2}>
          {detail.title}
        </Descriptions.Item>
        <Descriptions.Item label={t("优先级")}>
          <Tag color={priorityColor[detail.priority] ?? "default"}>
            {labelOf(priorityOptions, detail.priority)}
          </Tag>
        </Descriptions.Item>
        <Descriptions.Item label={t("分类")}>
          {detail.category ?? "-"}
        </Descriptions.Item>
        <Descriptions.Item label={t("创建人")}>
          {detail.creator_id ?? "-"}
        </Descriptions.Item>
        <Descriptions.Item label={t("负责人")}>
          {detail.assignee_id ?? "-"}
        </Descriptions.Item>
        <Descriptions.Item label={t("截止时间")} span={2}>
          {detail.due_at ?? "-"}
        </Descriptions.Item>
        <Descriptions.Item label={t("描述")} span={2}>
          {detail.description}
        </Descriptions.Item>
      </Descriptions>
      <div>
        <h3>{t("评论与流转")}</h3>
        <Timeline
          items={detail.comments.map((comment) => ({
            children: (
              <Space direction="vertical" size={2}>
                <span>{comment.body}</span>
                <span className="text-muted">
                  {comment.comment_type} · {comment.created_at}
                </span>
              </Space>
            ),
          }))}
        />
      </div>
    </Space>
  );
}

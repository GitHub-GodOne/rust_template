import { useTableQuery } from "../../../components/admin/useTableQuery";
import {
  ApartmentOutlined,
  DeleteOutlined,
  EditOutlined,
  PlusOutlined,
} from "@ant-design/icons";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Input, Modal, Popconfirm, Space, Switch, message } from "antd";
import type { ColumnsType } from "antd/es/table";
import { useState } from "react";
import {
  type SaveTenantParams,
  type TenantRecord,
  createTenant,
  deleteTenant,
  fetchTenants,
  updateTenant,
} from "../../../api/admin/tenants";
import { Form } from "../../../components/Form";
import { CrudPage } from "../../../components/admin/CrudPage";
import { CrudToolbar } from "../../../components/admin/CrudToolbar";
import { DataTable } from "../../../components/admin/DataTable";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { StatusTag } from "../../../components/admin/StatusTag";
import { useServerPagination } from "../../../components/admin/useServerPagination";
import { t, tData } from "../../../i18n";

export function TenantsPage() {
  const {
    page,
    setPage,
    pageSize,
    onChange: changePage,
  } = useServerPagination();
  const [keyword, setKeyword] = useState("");
  const [editing, setEditing] = useState<TenantRecord | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [form] = Form.useForm<SaveTenantParams>();
  const queryClient = useQueryClient();

  const tenantsQuery = useTableQuery(["admin-tenants"], fetchTenants, {
    page,
    page_size: pageSize,
    keyword: keyword || undefined,
  });

  const saveMutation = useMutation({
    mutationFn: (values: SaveTenantParams) =>
      editing ? updateTenant(editing.id, values) : createTenant(values),
    onSuccess: () => {
      message.success(t("租户已保存"));
      setFormOpen(false);
      setEditing(null);
      form.resetFields();
      queryClient.invalidateQueries({ queryKey: ["admin-tenants"] });
    },
  });

  const deleteMutation = useMutation({
    mutationFn: deleteTenant,
    onSuccess: () => {
      message.success(t("租户已删除"));
      queryClient.invalidateQueries({ queryKey: ["admin-tenants"] });
    },
  });

  const columns: ColumnsType<TenantRecord> = [
    { title: "ID", dataIndex: "id", width: 80 },
    {
      title: t("租户名称"),
      dataIndex: "name",
      width: 180,
      render: (value: string) => tData(value),
    },
    { title: t("租户编码"), dataIndex: "code", width: 180 },
    { title: t("说明"), dataIndex: "description", ellipsis: true },
    {
      title: t("状态"),
      dataIndex: "enabled",
      width: 100,
      render: (enabled) => <StatusTag active={enabled} />,
    },
    {
      title: t("部门管理"),
      dataIndex: "departments_enabled",
      width: 110,
      render: (enabled) => <StatusTag active={enabled} />,
    },
    {
      title: t("系统租户"),
      dataIndex: "is_system",
      width: 110,
      render: (isSystem) => <StatusTag active={isSystem} />,
    },
    { title: t("创建时间"), dataIndex: "created_at", width: 210 },
    {
      title: t("操作"),
      key: "actions",
      width: 180,
      render: (_, record) => (
        <Space>
          <PermissionButton
            size="small"
            icon={<EditOutlined />}
            permission="system:tenant:update"
            onClick={() => {
              setEditing(record);
              form.setFieldsValue({
                name: record.name,
                code: record.code,
                description: record.description,
                enabled: record.enabled,
                departments_enabled: record.departments_enabled,
              });
              setFormOpen(true);
            }}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除租户？")}
            onConfirm={() => deleteMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              disabled={record.is_system}
              icon={<DeleteOutlined />}
              permission="system:tenant:delete"
            >
              {t("删除")}
            </PermissionButton>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  return (
    <CrudPage
      title={t("租户管理")}
      subtitle={t("维护平台租户，作为用户、角色和后续业务数据隔离的基础")}
      breadcrumb={[t("系统管理"), t("租户管理")]}
      icon={<ApartmentOutlined />}
      toolbar={
        <Space wrap>
          <Input.Search
            allowClear
            placeholder={t("搜索租户名称、编码")}
            className="admin-search-input"
            onSearch={(value) => {
              setPage(1);
              setKeyword(value);
            }}
          />
          <CrudToolbar
            actions={[
              {
                key: "create",
                label: t("新增"),
                icon: <PlusOutlined />,
                primary: true,
                permission: "system:tenant:create",
                onClick: () => {
                  setEditing(null);
                  form.resetFields();
                  form.setFieldsValue({
                    enabled: true,
                    departments_enabled: false,
                  });
                  setFormOpen(true);
                },
              },
            ]}
          />
        </Space>
      }
    >
      <DataTable<TenantRecord>
        columns={columns}
        pageSource={tenantsQuery.pageSource}
        dataSource={tenantsQuery.data?.items ?? []}
        loading={tenantsQuery.isFetching}
        pagination={{
          current: page,
          pageSize,
          total: tenantsQuery.data?.total ?? 0,
          onChange: changePage,
        }}
      />
      <Modal
        title={editing ? t("编辑租户") : t("新增租户")}
        open={formOpen}
        onCancel={() => setFormOpen(false)}
        onOk={() => form.submit()}
        confirmLoading={saveMutation.isPending}
      >
        <Form
          catalogPage="tenants"
          operation={editing ? "Update" : "Create"}
          form={form}
          layout="vertical"
          onFinish={(values) => saveMutation.mutate(values)}
        >
          <Form.Item
            name="name"
            label={t("租户名称")}
            rules={[{ required: true }]}
          >
            <Input />
          </Form.Item>
          <Form.Item
            name="code"
            label={t("租户编码")}
            rules={[{ required: true }]}
          >
            <Input disabled={editing?.is_system} />
          </Form.Item>
          <Form.Item name="description" label={t("说明")}>
            <Input.TextArea rows={3} />
          </Form.Item>
          <Form.Item name="enabled" label={t("启用")} valuePropName="checked">
            <Switch />
          </Form.Item>
          <Form.Item
            name="departments_enabled"
            label={t("启用部门管理")}
            valuePropName="checked"
          >
            <Switch />
          </Form.Item>
        </Form>
      </Modal>
    </CrudPage>
  );
}

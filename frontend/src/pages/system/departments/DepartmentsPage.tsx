import { useTableQuery } from "../../../components/admin/useTableQuery";
import {
  BranchesOutlined,
  DeleteOutlined,
  EditOutlined,
  PlusOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Select,
  Space,
  Switch,
  message,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import { useState } from "react";
import {
  type DepartmentRecord,
  type SaveDepartmentParams,
  createDepartment,
  deleteDepartment,
  fetchDepartments,
  updateDepartment,
} from "../../../api/admin/departments";
import { fetchTenants } from "../../../api/admin/tenants";
import { Form } from "../../../components/Form";
import { CrudPage } from "../../../components/admin/CrudPage";
import { CrudToolbar } from "../../../components/admin/CrudToolbar";
import { DataTable } from "../../../components/admin/DataTable";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { StatusTag } from "../../../components/admin/StatusTag";
import { useServerPagination } from "../../../components/admin/useServerPagination";
import { t, tData } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";

export function DepartmentsPage() {
  const {
    page,
    setPage,
    pageSize,
    onChange: changePage,
  } = useServerPagination();
  const [keyword, setKeyword] = useState("");
  const [editing, setEditing] = useState<DepartmentRecord | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [form] = Form.useForm<SaveDepartmentParams>();
  const queryClient = useQueryClient();
  const effectiveDataScope = useAuthStore((state) => state.effectiveDataScope);
  const showTenantSelect = effectiveDataScope === "all";

  const departmentsQuery = useTableQuery(
    ["admin-departments"],
    fetchDepartments,
    {
      page,
      page_size: pageSize,
      keyword: keyword || undefined,
    },
  );
  const allDepartmentsQuery = useQuery({
    queryKey: ["admin-departments-all"],
    queryFn: () => fetchDepartments({ page: 1, page_size: 100 }),
  });
  const tenantsQuery = useQuery({
    queryKey: ["admin-tenants-all"],
    queryFn: () => fetchTenants({ page: 1, page_size: 100 }),
    enabled: showTenantSelect,
  });

  const saveMutation = useMutation({
    mutationFn: (values: SaveDepartmentParams) =>
      editing ? updateDepartment(editing.id, values) : createDepartment(values),
    onSuccess: () => {
      message.success(t("部门已保存"));
      setFormOpen(false);
      setEditing(null);
      form.resetFields();
      queryClient.invalidateQueries({ queryKey: ["admin-departments"] });
    },
  });

  const deleteMutation = useMutation({
    mutationFn: deleteDepartment,
    onSuccess: () => {
      message.success(t("部门已删除"));
      queryClient.invalidateQueries({ queryKey: ["admin-departments"] });
    },
  });

  const tenantName = (tenantId: number) =>
    (tenantsQuery.data?.items ?? []).find((tenant) => tenant.id === tenantId)
      ?.name ?? tenantId;
  const departmentName = (departmentId?: number | null) =>
    departmentId
      ? ((allDepartmentsQuery.data?.items ?? []).find(
          (department) => department.id === departmentId,
        )?.name ?? departmentId)
      : t("顶级部门");

  const columns: ColumnsType<DepartmentRecord> = [
    { title: "ID", dataIndex: "id", width: 80 },
    {
      title: t("部门名称"),
      dataIndex: "name",
      width: 180,
      render: (value: string) => tData(value),
    },
    { title: t("部门编码"), dataIndex: "code", width: 180 },
    {
      title: t("租户"),
      dataIndex: "tenant_id",
      width: 150,
      render: tenantName,
    },
    {
      title: t("上级部门"),
      dataIndex: "parent_id",
      width: 150,
      render: departmentName,
    },
    { title: t("排序"), dataIndex: "sort_order", width: 90 },
    {
      title: t("启用"),
      dataIndex: "enabled",
      width: 90,
      render: (enabled) => <StatusTag active={enabled} />,
    },
    {
      title: t("系统部门"),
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
            permission="system:department:update"
            onClick={() => {
              setEditing(record);
              form.setFieldsValue({
                tenant_id: record.tenant_id,
                parent_id: record.parent_id,
                name: record.name,
                code: record.code,
                description: record.description,
                sort_order: record.sort_order,
                enabled: record.enabled,
              });
              setFormOpen(true);
            }}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除部门？")}
            onConfirm={() => deleteMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              disabled={record.is_system}
              icon={<DeleteOutlined />}
              permission="system:department:delete"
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
      title={t("部门管理")}
      subtitle={t("维护租户组织结构，为用户多部门归属和部门数据范围提供基础")}
      breadcrumb={[t("系统管理"), t("部门管理")]}
      icon={<BranchesOutlined />}
      toolbar={
        <Space wrap>
          <Input.Search
            allowClear
            placeholder={t("搜索部门名称、编码")}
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
                permission: "system:department:create",
                onClick: () => {
                  setEditing(null);
                  form.resetFields();
                  form.setFieldsValue({ enabled: true, sort_order: 0 });
                  setFormOpen(true);
                },
              },
            ]}
          />
        </Space>
      }
    >
      <DataTable<DepartmentRecord>
        columns={columns}
        pageSource={departmentsQuery.pageSource}
        dataSource={departmentsQuery.data?.items ?? []}
        loading={departmentsQuery.isFetching}
        pagination={{
          current: page,
          pageSize,
          total: departmentsQuery.data?.total ?? 0,
          onChange: changePage,
        }}
      />
      <Modal
        title={editing ? t("编辑部门") : t("新增部门")}
        open={formOpen}
        onCancel={() => setFormOpen(false)}
        onOk={() => form.submit()}
        confirmLoading={saveMutation.isPending}
      >
        <Form
          catalogPage="departments"
          operation={editing ? "Update" : "Create"}
          form={form}
          layout="vertical"
          onFinish={(values) => saveMutation.mutate(values)}
        >
          {showTenantSelect ? (
            <Form.Item
              name="tenant_id"
              label={t("租户")}
              rules={[{ required: true }]}
            >
              <Select
                placeholder={t("请选择租户")}
                options={(tenantsQuery.data?.items ?? []).map((tenant) => ({
                  value: tenant.id,
                  label: `${tenant.name}（${tenant.code}）`,
                }))}
              />
            </Form.Item>
          ) : null}
          <Form.Item name="parent_id" label={t("上级部门")}>
            <Select
              allowClear
              placeholder={t("不选择则为顶级部门")}
              options={(allDepartmentsQuery.data?.items ?? [])
                .filter((department) => department.id !== editing?.id)
                .map((department) => ({
                  value: department.id,
                  label: `${department.name}（${department.code}）`,
                }))}
            />
          </Form.Item>
          <Form.Item
            name="name"
            label={t("部门名称")}
            rules={[{ required: true }]}
          >
            <Input />
          </Form.Item>
          <Form.Item
            name="code"
            label={t("部门编码")}
            rules={[{ required: true }]}
          >
            <Input disabled={editing?.is_system} />
          </Form.Item>
          <Form.Item name="description" label={t("说明")}>
            <Input.TextArea rows={3} />
          </Form.Item>
          <Form.Item name="sort_order" label={t("排序")}>
            <InputNumber className="admin-full-width" />
          </Form.Item>
          <Form.Item name="enabled" label={t("启用")} valuePropName="checked">
            <Switch />
          </Form.Item>
        </Form>
      </Modal>
    </CrudPage>
  );
}

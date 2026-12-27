import { FileRootsPanel } from "./FileRootsPanel";
import { useTableQuery } from "../../../components/admin/useTableQuery";
import {
  CheckCircleOutlined,
  CloudServerOutlined,
  DeleteOutlined,
  EditOutlined,
  PlusOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Input,
  Modal,
  Popconfirm,
  Select,
  Space,
  Switch,
  Tabs,
  Tag,
  Typography,
  message,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import { useMemo, useState } from "react";
import {
  type SaveStorageBucketParams,
  type SaveStorageProfileParams,
  type StorageBucketRecord,
  type StorageProfileRecord,
  createStorageBucket,
  createStorageProfile,
  deleteStorageBucket,
  deleteStorageProfile,
  fetchStorageBuckets,
  fetchStorageProfiles,
  testStorageProfile,
  updateStorageBucket,
  updateStorageProfile,
} from "../../../api/admin/storage";
import { fetchTenants } from "../../../api/admin/tenants";
import { Form } from "../../../components/Form";
import { CrudPage } from "../../../components/admin/CrudPage";
import { CrudToolbar } from "../../../components/admin/CrudToolbar";
import { DataTable } from "../../../components/admin/DataTable";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { StatusTag } from "../../../components/admin/StatusTag";
import { useServerPagination } from "../../../components/admin/useServerPagination";
import { t } from "../../../i18n";
import { useSearchParams } from "react-router-dom";
import { PublicSpacesPanel } from "./PublicSpacesPanel";
import { useAuthStore } from "../../../stores/auth";

const providerOptions = [
  { value: "local", label: t("本地存储") },
  { value: "s3_compatible", label: t("S3 兼容 / R2 / MinIO") },
];

export function StorageProfilesPage() {
  const {
    page,
    setPage,
    pageSize,
    onChange: changePage,
  } = useServerPagination();
  const [keyword, setKeyword] = useState("");
  const [selectedProfileId, setSelectedProfileId] = useState<number>();
  const [editingProfile, setEditingProfile] =
    useState<StorageProfileRecord | null>(null);
  const [profileOpen, setProfileOpen] = useState(false);
  const [editingBucket, setEditingBucket] =
    useState<StorageBucketRecord | null>(null);
  const [bucketOpen, setBucketOpen] = useState(false);
  const [profileForm] = Form.useForm<SaveStorageProfileParams>();
  const [bucketForm] = Form.useForm<SaveStorageBucketParams>();
  const [search, setSearch] = useSearchParams();
  const canShare = useAuthStore((s) => s.roles.some(role => role.code === "super_admin"));
  const canSeeRoots = useAuthStore((s)=>s.hasPermission("system:setting:list"));
  const currentTenant = useAuthStore((state) => state.tenant);
  const effectiveDataScope = useAuthStore((state) => state.effectiveDataScope);
  const queryClient = useQueryClient();

  const profilesQuery = useTableQuery(
    ["admin-storage-profiles"],
    fetchStorageProfiles,
    {
      page,
      page_size: pageSize,
      keyword: keyword || undefined,
    },
  );
  const tenantsQuery = useQuery({
    queryKey: ["admin-storage-tenants"],
    enabled: effectiveDataScope === "all",
    queryFn: () => fetchTenants({ page: 1, page_size: 100 }),
  });
  const tenantOptions = useMemo(() => {
    const tenants = tenantsQuery.data?.items ?? [];
    if (
      currentTenant &&
      !tenants.some((tenant) => tenant.id === currentTenant.id)
    ) {
      return [currentTenant, ...tenants];
    }
    return tenants;
  }, [currentTenant, tenantsQuery.data?.items]);
  const defaultTenantId = currentTenant?.id ?? tenantOptions[0]?.id;
  const profiles = profilesQuery.data?.items ?? [];
  const activeProfileId = selectedProfileId ?? profiles[0]?.id;
  const activeProfile = useMemo(
    () => profiles.find((profile) => profile.id === activeProfileId),
    [activeProfileId, profiles],
  );

  const bucketsQuery = useQuery({
    queryKey: ["admin-storage-buckets", activeProfileId],
    enabled: Boolean(activeProfileId),
    queryFn: () => fetchStorageBuckets(activeProfileId ?? 0),
  });

  const saveProfileMutation = useMutation({
    mutationFn: (values: SaveStorageProfileParams) => {
      const payload = {
        ...values,
        tenant_id:
          values.tenant_id ?? editingProfile?.tenant_id ?? defaultTenantId,
      };
      return editingProfile
        ? updateStorageProfile(editingProfile.id, payload)
        : createStorageProfile(payload);
    },
    onSuccess: (profile) => {
      message.success(t("存储配置已保存"));
      setProfileOpen(false);
      setEditingProfile(null);
      setSelectedProfileId(profile.id);
      queryClient.invalidateQueries({ queryKey: ["admin-storage-profiles"] });
    },
  });

  const deleteProfileMutation = useMutation({
    mutationFn: deleteStorageProfile,
    onSuccess: () => {
      message.success(t("存储配置已删除"));
      setSelectedProfileId(undefined);
      queryClient.invalidateQueries({ queryKey: ["admin-storage-profiles"] });
    },
  });

  const testProfileMutation = useMutation({
    mutationFn: testStorageProfile,
    onSuccess: (result) => {
      if (result.ok) {
        message.success(result.message);
        return;
      }
      message.warning(result.message);
    },
  });

  const saveBucketMutation = useMutation({
    mutationFn: (values: SaveStorageBucketParams) => {
      const payload = {
        ...values,
        tenant_id:
          values.tenant_id ??
          editingBucket?.tenant_id ??
          activeProfile?.tenant_id,
      };
      return editingBucket
        ? updateStorageBucket(editingBucket.id, payload)
        : createStorageBucket(activeProfileId ?? 0, payload);
    },
    onSuccess: () => {
      message.success(t("桶配置已保存"));
      setBucketOpen(false);
      setEditingBucket(null);
      queryClient.invalidateQueries({ queryKey: ["admin-storage-buckets"] });
      queryClient.invalidateQueries({ queryKey: ["admin-storage-profiles"] });
    },
  });

  const deleteBucketMutation = useMutation({
    mutationFn: deleteStorageBucket,
    onSuccess: () => {
      message.success(t("桶配置已删除"));
      queryClient.invalidateQueries({ queryKey: ["admin-storage-buckets"] });
      queryClient.invalidateQueries({ queryKey: ["admin-storage-profiles"] });
    },
  });

  const openCreateProfile = () => {
    setEditingProfile(null);
    profileForm.resetFields();
    profileForm.setFieldsValue({
      tenant_id: defaultTenantId,
      provider: "local",
      enabled: true,
      is_default: false,
      path_style: false,
    });
    setProfileOpen(true);
  };

  const openEditProfile = (record: StorageProfileRecord) => {
    setEditingProfile(record);
    profileForm.setFieldsValue(record);
    setProfileOpen(true);
  };

  const openCreateBucket = () => {
    setEditingBucket(null);
    bucketForm.resetFields();
    bucketForm.setFieldsValue({
      tenant_id: activeProfile?.tenant_id,
      enabled: true,
      is_default: false,
    });
    setBucketOpen(true);
  };

  const openEditBucket = (record: StorageBucketRecord) => {
    setEditingBucket(record);
    bucketForm.setFieldsValue(record);
    setBucketOpen(true);
  };

  const profileColumns: ColumnsType<StorageProfileRecord> = [
    { title: "ID", dataIndex: "id", width: 80 },
    { title: t("名称"), dataIndex: "name", width: 180, ellipsis: true },
    { title: t("编码"), dataIndex: "code", width: 170, ellipsis: true },
    {
      title: t("类型"),
      dataIndex: "provider",
      width: 150,
      render: (value) => <Tag icon={<CloudServerOutlined />}>{value}</Tag>,
    },
    {
      title: t("本地路径 / Endpoint"),
      key: "location",
      width: 300,
      render: (_, record) => {
        const value =
          record.provider === "local" ? record.local_root : record.endpoint;
        if (!value) {
          return <Typography.Text type="secondary">-</Typography.Text>;
        }
        return (
          <Typography.Text
            ellipsis={{ tooltip: value }}
            copyable={{
              text: value,
              tooltips: [
                record.provider === "local"
                  ? t("复制本地路径")
                  : t("复制 Endpoint"),
                t("已复制"),
              ],
            }}
            style={{ maxWidth: 260 }}
          >
            {value}
          </Typography.Text>
        );
      },
    },
    {
      title: t("存储桶 / Region"),
      key: "bucket-region",
      width: 160,
      ellipsis: true,
      render: (_, record) =>
        record.provider === "local"
          ? (record.storage_bucket_name ?? "-")
          : (record.region ?? "-"),
    },
    {
      title: t("启用"),
      dataIndex: "enabled",
      width: 90,
      render: (value) => <StatusTag active={value} />,
    },
    {
      title: t("默认"),
      dataIndex: "is_default",
      width: 90,
      render: (value) => <StatusTag active={value} />,
    },
    { title: t("创建时间"), dataIndex: "created_at", width: 210 },
    {
      title: t("操作"),
      key: "actions",
      width: 280,
      render: (_, record) => (
        <Space>
          <PermissionButton
            size="small"
            permission="system:storage:list"
            onClick={() => setSelectedProfileId(record.id)}
          >
            {t("桶配置")}
          </PermissionButton>
          <PermissionButton
            size="small"
            icon={<CheckCircleOutlined />}
            permission="system:storage:test"
            loading={testProfileMutation.isPending}
            onClick={() => testProfileMutation.mutate(record.id)}
          >
            {t("测试")}
          </PermissionButton>
          <PermissionButton
            size="small"
            icon={<EditOutlined />}
            permission="system:storage:update"
            onClick={() => openEditProfile(record)}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除存储配置？")}
            onConfirm={() => deleteProfileMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              icon={<DeleteOutlined />}
              permission="system:storage:delete"
            >
              {t("删除")}
            </PermissionButton>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  const bucketColumns: ColumnsType<StorageBucketRecord> = [
    { title: "ID", dataIndex: "id", width: 80 },
    { title: t("名称"), dataIndex: "name", width: 180, ellipsis: true },
    { title: t("桶"), dataIndex: "bucket", width: 180, ellipsis: true },
    {
      title: t("基础 Prefix"),
      dataIndex: "base_prefix",
      width: 180,
      ellipsis: true,
      render: (value) => value ?? "-",
    },
    {
      title: t("本地根目录"),
      dataIndex: "local_root",
      width: 240,
      ellipsis: true,
      render: (value) => value ?? "-",
    },
    {
      title: t("公开前缀"),
      dataIndex: "public_prefix",
      width: 220,
      ellipsis: true,
      render: (value) => value ?? "-",
    },
    {
      title: t("启用"),
      dataIndex: "enabled",
      width: 90,
      render: (value) => <StatusTag active={value} />,
    },
    {
      title: t("默认"),
      dataIndex: "is_default",
      width: 90,
      render: (value) => <StatusTag active={value} />,
    },
    {
      title: t("操作"),
      key: "actions",
      width: 180,
      render: (_, record) => (
        <Space>
          <PermissionButton
            size="small"
            icon={<EditOutlined />}
            permission="system:storage:update"
            onClick={() => openEditBucket(record)}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除桶配置？")}
            onConfirm={() => deleteBucketMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              icon={<DeleteOutlined />}
              permission="system:storage:delete"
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
      title={t("存储配置")}
      subtitle={t("统一配置本地存储、Cloudflare R2 和 S3 兼容资源桶")}
      breadcrumb={[t("存储管理"), t("存储配置")]}
      icon={<CloudServerOutlined />}
    >
      <Tabs
        activeKey={search.get("tab") ?? "profiles"}
        onChange={(key) => setSearch({tab: key}, {replace:true})}
        items={[
          {
            key: "profiles",
            label: t("存储配置"),
            children: (
              <Space direction="vertical" size="middle" className="full-width">
                <Space wrap>
                  <Input.Search
                    allowClear
                    placeholder={t("搜索名称、编码")}
                    onSearch={(value) => {
                      setPage(1);
                      setKeyword(value);
                    }}
                    className="admin-search-input"
                  />
                  <CrudToolbar
                    actions={[
                      {
                        key: "create",
                        label: t("新增配置"),
                        icon: <PlusOutlined />,
                        primary: true,
                        permission: "system:storage:create",
                        onClick: openCreateProfile,
                      },
                    ]}
                  />
                </Space>
                <DataTable<StorageProfileRecord>
                  columns={profileColumns}
                  pageSource={profilesQuery.pageSource}
                  dataSource={profiles}
                  loading={profilesQuery.isFetching}
                  rowClassName={(record) =>
                    record.id === activeProfileId ? "selected-list-item" : ""
                  }
                  pagination={{
                    current: page,
                    pageSize,
                    total: profilesQuery.data?.total ?? 0,
                    onChange: changePage,
                  }}
                />
              </Space>
            ),
          },
          {
            key: "buckets",
            label: t("桶配置"),
            children: (
              <Space direction="vertical" size="middle" className="full-width">
                <Space wrap>
                  <Select
                    placeholder={t("选择存储配置")}
                    value={activeProfileId}
                    options={profiles.map((profile) => ({
                      value: profile.id,
                      label: `${profile.name} / ${profile.provider}`,
                    }))}
                    className="admin-filter-select"
                    onChange={setSelectedProfileId}
                  />
                  {activeProfile ? (
                    <Tag color="blue">{activeProfile.code}</Tag>
                  ) : null}
                  <CrudToolbar
                    actions={[
                      {
                        key: "create-bucket",
                        label: t("新增桶"),
                        icon: <PlusOutlined />,
                        primary: true,
                        permission: "system:storage:create",
                        disabled: !activeProfileId,
                        onClick: openCreateBucket,
                      },
                    ]}
                  />
                </Space>
                <DataTable<StorageBucketRecord>
                  columns={bucketColumns}
                  dataSource={bucketsQuery.data ?? []}
                  loading={bucketsQuery.isFetching}
                  pagination={false}
                />
              </Space>
            ),
          },
          ...(canShare ? [{key:"public", label:t("公共访问"), children:<PublicSpacesPanel/>}] : []),
          ...(canSeeRoots ? [{ key: "roots", label: t("文件管理根目录"), children: <FileRootsPanel /> }] : []),
        ]}
      />
      <Modal
        title={editingProfile ? t("编辑存储配置") : t("新增存储配置")}
        open={profileOpen}
        onCancel={() => setProfileOpen(false)}
        onOk={() => profileForm.submit()}
        confirmLoading={saveProfileMutation.isPending}
        width={720}
      >
        <Form
          form={profileForm}
          layout="vertical"
          onFinish={(values) => saveProfileMutation.mutate(values)}
        >
          <Form.Item
            name="tenant_id"
            label={t("所属租户")}
            rules={[{ required: true }]}
          >
            <Select
              disabled={Boolean(editingProfile) || effectiveDataScope !== "all"}
              options={tenantOptions.map((tenant) => ({
                value: tenant.id,
                label: `${tenant.name} / ${tenant.code}`,
              }))}
              placeholder={t("请选择租户")}
            />
          </Form.Item>
          <Form.Item name="name" label={t("名称")} rules={[{ required: true }]}>
            <Input />
          </Form.Item>
          <Form.Item name="code" label={t("编码")} rules={[{ required: true }]}>
            <Input />
          </Form.Item>
          <Form.Item
            name="provider"
            label={t("存储类型")}
            rules={[{ required: true }]}
          >
            <Select options={providerOptions} />
          </Form.Item>
          <Form.Item name="endpoint" label="Endpoint">
            <Input placeholder={t("R2 / MinIO / S3 兼容服务地址")} />
          </Form.Item>
          <Form.Item name="region" label="Region">
            <Input />
          </Form.Item>
          <Form.Item name="access_key_id" label="Access Key ID">
            <Input />
          </Form.Item>
          <Form.Item name="secret_access_key" label="Secret Access Key">
            <Input.Password />
          </Form.Item>
          <Form.Item name="public_base_url" label={t("公开访问 Base URL")}>
            <Input />
          </Form.Item>
          <Form.Item name="description" label={t("说明")}>
            <Input.TextArea rows={2} />
          </Form.Item>
          <Space wrap>
            <Form.Item name="enabled" valuePropName="checked">
              <Switch
                checkedChildren={t("启用")}
                unCheckedChildren={t("停用")}
              />
            </Form.Item>
            <Form.Item name="is_default" valuePropName="checked">
              <Switch
                checkedChildren={t("默认")}
                unCheckedChildren={t("普通")}
              />
            </Form.Item>
            <Form.Item name="path_style" valuePropName="checked">
              <Switch
                checkedChildren="Path Style"
                unCheckedChildren="Virtual Host"
              />
            </Form.Item>
          </Space>
        </Form>
      </Modal>
      <Modal
        title={editingBucket ? t("编辑桶配置") : t("新增桶配置")}
        open={bucketOpen}
        onCancel={() => setBucketOpen(false)}
        onOk={() => bucketForm.submit()}
        confirmLoading={saveBucketMutation.isPending}
        width={680}
      >
        <Form
          form={bucketForm}
          layout="vertical"
          onFinish={(values) => saveBucketMutation.mutate(values)}
        >
          <Form.Item name="tenant_id" label={t("所属租户")}>
            <Select
              disabled
              options={tenantOptions.map((tenant) => ({
                value: tenant.id,
                label: `${tenant.name} / ${tenant.code}`,
              }))}
              placeholder={t("跟随当前存储配置")}
            />
          </Form.Item>
          <Form.Item name="name" label={t("名称")} rules={[{ required: true }]}>
            <Input />
          </Form.Item>
          <Form.Item
            name="bucket"
            label={t("桶 / 本地桶标识")}
            rules={[{ required: true }]}
          >
            <Input />
          </Form.Item>
          <Form.Item name="base_prefix" label={t("基础 Prefix")}>
            <Input />
          </Form.Item>
          <Form.Item name="local_root" label={t("本地根目录")}>
            <Input
              placeholder={t(
                "本地存储使用，例如 storage/uploads/platform-assets",
              )}
            />
          </Form.Item>
          <Form.Item name="public_prefix" label={t("公开访问 Prefix")}>
            <Input />
          </Form.Item>
          <Space wrap>
            <Form.Item name="enabled" valuePropName="checked">
              <Switch
                checkedChildren={t("启用")}
                unCheckedChildren={t("停用")}
              />
            </Form.Item>
            <Form.Item name="is_default" valuePropName="checked">
              <Switch
                checkedChildren={t("默认")}
                unCheckedChildren={t("普通")}
              />
            </Form.Item>
          </Space>
        </Form>
      </Modal>
    </CrudPage>
  );
}

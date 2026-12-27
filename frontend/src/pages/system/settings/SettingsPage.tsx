import {
  ControlOutlined,
  DeleteOutlined,
  EditOutlined,
  PlusOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Card,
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
import { useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import {
  type DictItemRecord,
  type DictTypeRecord,
  type SaveDictItemParams,
  type SaveDictTypeParams,
  createDictItem,
  createDictType,
  deleteDictItem,
  deleteDictType,
  fetchDictItems,
  fetchDictTypes,
  updateDictItem,
  updateDictType,
} from "../../../api/admin/dicts";
import {
  type SaveSettingParams,
  type SettingRecord,
  createSetting,
  deleteSetting,
  fetchSettings,
  updateSetting,
} from "../../../api/admin/settings";
import { Form } from "../../../components/Form";
import { CrudPage } from "../../../components/admin/CrudPage";
import { CrudToolbar } from "../../../components/admin/CrudToolbar";
import { DataTable } from "../../../components/admin/DataTable";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { useServerPagination } from "../../../components/admin/useServerPagination";
import { useTableQuery } from "../../../components/admin/useTableQuery";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { CertificateSettingsPanel } from "./CertificateSettingsPanel";
import { ChatSettingsPanel } from "./ChatSettingsPanel";
import { DatabaseSourcesPanel } from "./DatabaseSourcesPanel";
import { DdnsSettingsPanel } from "./DdnsSettingsPanel";
import { PrimaryDatabasePanel } from "./PrimaryDatabasePanel";
import { ClaurstSettingsPanel } from "./ClaurstSettingsPanel";
import { ProjectConfigPanel } from "./ProjectConfigPanel";
import { VisibilityPanel } from "./VisibilityPanel";
import { MobileFullscreenPanel } from "./MobileFullscreenPanel";
import { settingsAccess } from "./settingsAccess";

type IpAccessForm = {
  allowlist: string;
  blocklist: string;
};

const SECURITY_ALLOWLIST_KEY = "security.admin_ip_allowlist";
const SECURITY_BLOCKLIST_KEY = "security.admin_ip_blocklist";

function SecurityIpAccessPanel() {
  const [form] = Form.useForm<IpAccessForm>();
  const queryClient = useQueryClient();
  const settingsQuery = useQuery({
    queryKey: ["admin-security-ip-settings"],
    queryFn: () =>
      fetchSettings({ group_key: "security", page: 1, page_size: 100 }),
  });
  const items = settingsQuery.data?.items ?? [];
  const allowlistSetting = items.find(
    (item) => item.key === SECURITY_ALLOWLIST_KEY,
  );
  const blocklistSetting = items.find(
    (item) => item.key === SECURITY_BLOCKLIST_KEY,
  );

  useEffect(() => {
    if (allowlistSetting || blocklistSetting) {
      form.setFieldsValue({
        allowlist: allowlistSetting?.value ?? "",
        blocklist: blocklistSetting?.value ?? "",
      });
    }
  }, [allowlistSetting, blocklistSetting, form]);

  const saveMutation = useMutation({
    mutationFn: async (values: IpAccessForm) => {
      if (!allowlistSetting || !blocklistSetting) {
        throw new Error(t("黑白名单配置尚未完成数据库升级"));
      }
      const payload = (
        setting: SettingRecord,
        value: string,
      ): SaveSettingParams => ({
        key: setting.key,
        name: setting.name,
        group_key: setting.group_key,
        value: value.trim(),
        value_type: setting.value_type,
        default_value: setting.default_value,
        description: setting.description,
        is_public: setting.is_public,
        is_builtin: setting.is_builtin,
        is_encrypted: setting.is_encrypted,
        sort_order: setting.sort_order,
      });
      await updateSetting(
        allowlistSetting.id,
        payload(allowlistSetting, values.allowlist),
      );
      return updateSetting(
        blocklistSetting.id,
        payload(blocklistSetting, values.blocklist),
      );
    },
    onSuccess: () => {
      message.success(t("黑白名单已保存"));
      queryClient.invalidateQueries({
        queryKey: ["admin-security-ip-settings"],
      });
      queryClient.invalidateQueries({ queryKey: ["admin-settings"] });
    },
  });

  return (
    <Card
      className="admin-card"
      title={t("后台访问黑白名单")}
      loading={settingsQuery.isFetching}
    >
      <Alert
        showIcon
        type="warning"
        message={t("黑名单优先于白名单")}
        description={t(
          "白名单填写后只允许白名单中的 IP 或 CIDR 访问后台；黑名单命中后始终拒绝访问。留空表示该列表不限制。本机地址仍可用于修复白名单配置，但如果本机地址加入黑名单也会被拒绝。",
        )}
        style={{ marginBottom: 16 }}
      />
      <Form
        form={form}
        layout="vertical"
        onFinish={(values) => saveMutation.mutate(values)}
      >
        <Form.Item
          name="allowlist"
          label={t("后台访问白名单")}
          extra={t(
            "每行填写一个 IP 或 CIDR，例如 203.0.113.8 或 192.168.1.0/24",
          )}
        >
          <Input.TextArea rows={5} placeholder={t("留空表示允许所有 IP")} />
        </Form.Item>
        <Form.Item
          name="blocklist"
          label={t("后台访问黑名单")}
          extra={t("每行填写一个要拒绝的 IP 或 CIDR，黑名单优先级更高")}
        >
          <Input.TextArea rows={5} placeholder={t("留空表示不拒绝任何 IP")} />
        </Form.Item>
        <PermissionButton
          type="primary"
          htmlType="submit"
          loading={saveMutation.isPending}
          permission="system:setting:update"
        >
          {t("保存黑白名单")}
        </PermissionButton>
      </Form>
    </Card>
  );
}

const valueTypeOptions = [
  { value: "string", label: t("字符串") },
  { value: "number", label: t("数字") },
  { value: "boolean", label: t("布尔") },
  { value: "json", label: "JSON" },
  { value: "secret", label: t("密文") },
];

export function SettingsPage() {
  const [params, setParams] = useSearchParams();
  const hasPermission = useAuthStore((s) => s.hasPermission);
  const isSuper = useAuthStore((s) =>
    s.roles.some((role) => role.code === "super_admin"),
  );
  const permitted = (key: string) =>
    key === "mobile" ||
    settingsAccess[key].some(hasPermission) &&
    (!["visibility", "project", "claurst"].includes(key) || isSuper) &&
    (key !== "primary" || hasPermission("system:database:manage"));
  const requested = params.get("tab") ?? "settings";
  const activeTab =
    Object.hasOwn(settingsAccess, requested) && permitted(requested)
      ? requested
      : Object.keys(settingsAccess).find(permitted);
  const networkTabs = [
    ...(hasPermission("system:ddns:view")
      ? [
          {
            key: "ipv6",
            label: t("共享认证与 IPv6"),
            children: <DdnsSettingsPanel />,
          },
        ]
      : []),
    ...(hasPermission("system:certificate:list")
      ? [
          {
            key: "certificates",
            label: t("证书与隧道"),
            children: <CertificateSettingsPanel />,
          },
        ]
      : []),
  ];
  const panel =
    networkTabs.find((item) => item.key === params.get("panel"))?.key ??
    networkTabs[0]?.key;

  const {
    page: settingPage,
    setPage: setSettingPage,
    pageSize: settingPageSize,
    onChange: changeSettingPage,
  } = useServerPagination();
  const [settingKeyword, setSettingKeyword] = useState("");
  const [editingSetting, setEditingSetting] = useState<SettingRecord | null>(
    null,
  );
  const [settingOpen, setSettingOpen] = useState(false);
  const {
    page: dictPage,
    pageSize: dictPageSize,
    onChange: changeDictPage,
  } = useServerPagination();
  const [selectedDictTypeId, setSelectedDictTypeId] = useState<number>();
  const [editingDictType, setEditingDictType] = useState<DictTypeRecord | null>(
    null,
  );
  const [dictTypeOpen, setDictTypeOpen] = useState(false);
  const [editingDictItem, setEditingDictItem] = useState<DictItemRecord | null>(
    null,
  );
  const [dictItemOpen, setDictItemOpen] = useState(false);
  const [settingForm] = Form.useForm<SaveSettingParams>();
  const [dictTypeForm] = Form.useForm<SaveDictTypeParams>();
  const [dictItemForm] = Form.useForm<SaveDictItemParams>();
  const queryClient = useQueryClient();

  const settingsQuery = useTableQuery(
    ["admin-settings"],
    fetchSettings,
    {
      page: settingPage,
      page_size: settingPageSize,
      keyword: settingKeyword || undefined,
      exclude_file_roots: true,
    },
    { enabled: activeTab === "settings" },
  );
  const dictTypesQuery = useTableQuery(
    ["admin-dict-types"],
    fetchDictTypes,
    { page: dictPage, page_size: dictPageSize },
    { enabled: activeTab === "dicts" },
  );
  const activeDictTypeId =
    selectedDictTypeId ?? dictTypesQuery.data?.items[0]?.id;
  const dictItemsQuery = useQuery({
    queryKey: ["admin-dict-items", activeDictTypeId],
    queryFn: () => fetchDictItems(activeDictTypeId ?? 0),
    enabled: activeTab === "dicts" && Boolean(activeDictTypeId),
  });

  const saveSettingMutation = useMutation({
    mutationFn: (values: SaveSettingParams) =>
      editingSetting
        ? updateSetting(editingSetting.id, values)
        : createSetting(values),
    onSuccess: () => {
      message.success(t("配置已保存"));
      setSettingOpen(false);
      setEditingSetting(null);
      queryClient.invalidateQueries({ queryKey: ["admin-settings"] });
    },
  });
  const deleteSettingMutation = useMutation({
    mutationFn: deleteSetting,
    onSuccess: () => {
      message.success(t("配置已删除"));
      queryClient.invalidateQueries({ queryKey: ["admin-settings"] });
    },
  });
  const saveDictTypeMutation = useMutation({
    mutationFn: (values: SaveDictTypeParams) =>
      editingDictType
        ? updateDictType(editingDictType.id, values)
        : createDictType(values),
    onSuccess: () => {
      message.success(t("字典类型已保存"));
      setDictTypeOpen(false);
      setEditingDictType(null);
      queryClient.invalidateQueries({ queryKey: ["admin-dict-types"] });
    },
  });
  const deleteDictTypeMutation = useMutation({
    mutationFn: deleteDictType,
    onSuccess: () => {
      message.success(t("字典类型已删除"));
      queryClient.invalidateQueries({ queryKey: ["admin-dict-types"] });
    },
  });
  const saveDictItemMutation = useMutation({
    mutationFn: (values: SaveDictItemParams) =>
      editingDictItem
        ? updateDictItem(editingDictItem.id, values)
        : createDictItem(values),
    onSuccess: () => {
      message.success(t("字典项已保存"));
      setDictItemOpen(false);
      setEditingDictItem(null);
      queryClient.invalidateQueries({ queryKey: ["admin-dict-items"] });
    },
  });
  const deleteDictItemMutation = useMutation({
    mutationFn: deleteDictItem,
    onSuccess: () => {
      message.success(t("字典项已删除"));
      queryClient.invalidateQueries({ queryKey: ["admin-dict-items"] });
    },
  });

  const settingColumns: ColumnsType<SettingRecord> = [
    { title: t("配置键"), dataIndex: "key", width: 220 },
    { title: t("名称"), dataIndex: "name", width: 160 },
    {
      title: t("分组"),
      dataIndex: "group_key",
      width: 120,
      render: (value) => <Tag>{value}</Tag>,
    },
    { title: t("类型"), dataIndex: "value_type", width: 110 },
    { title: t("配置值"), dataIndex: "value", width: 260, ellipsis: true },
    {
      title: t("公开"),
      dataIndex: "is_public",
      width: 90,
      render: (value) => <Switch checked={value} disabled />,
    },
    {
      title: t("内置"),
      dataIndex: "is_builtin",
      width: 90,
      render: (value) => <Switch checked={value} disabled />,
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
            permission="system:setting:update"
            onClick={() => {
              setEditingSetting(record);
              settingForm.setFieldsValue(record);
              setSettingOpen(true);
            }}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除配置？")}
            onConfirm={() => deleteSettingMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              disabled={record.is_builtin}
              icon={<DeleteOutlined />}
              permission="system:setting:delete"
            >
              {t("删除")}
            </PermissionButton>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  const dictTypeColumns: ColumnsType<DictTypeRecord> = [
    { title: t("编码"), dataIndex: "code", width: 180 },
    { title: t("名称"), dataIndex: "name", width: 160 },
    {
      title: t("启用"),
      dataIndex: "enabled",
      width: 90,
      render: (value) => <Switch checked={value} disabled />,
    },
    {
      title: t("内置"),
      dataIndex: "is_builtin",
      width: 90,
      render: (value) => <Switch checked={value} disabled />,
    },
    {
      title: t("操作"),
      key: "actions",
      width: 240,
      render: (_, record) => (
        <Space>
          <PermissionButton
            size="small"
            onClick={() => setSelectedDictTypeId(record.id)}
            permission="system:dict:list"
          >
            {t("字典项")}
          </PermissionButton>
          <PermissionButton
            size="small"
            icon={<EditOutlined />}
            permission="system:dict:update"
            onClick={() => {
              setEditingDictType(record);
              dictTypeForm.setFieldsValue(record);
              setDictTypeOpen(true);
            }}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除字典类型？")}
            onConfirm={() => deleteDictTypeMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              disabled={record.is_builtin}
              permission="system:dict:delete"
            >
              {t("删除")}
            </PermissionButton>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  const dictItemColumns: ColumnsType<DictItemRecord> = [
    { title: t("标签"), dataIndex: "label", width: 160 },
    { title: t("值"), dataIndex: "value", width: 180 },
    {
      title: t("颜色"),
      dataIndex: "color",
      width: 120,
      render: (value) => (value ? <Tag color={value}>{value}</Tag> : "-"),
    },
    {
      title: t("启用"),
      dataIndex: "enabled",
      width: 90,
      render: (value) => <Switch checked={value} disabled />,
    },
    {
      title: t("默认"),
      dataIndex: "is_default",
      width: 90,
      render: (value) => <Switch checked={value} disabled />,
    },
    {
      title: t("操作"),
      key: "actions",
      width: 170,
      render: (_, record) => (
        <Space>
          <PermissionButton
            size="small"
            icon={<EditOutlined />}
            permission="system:dict:update"
            onClick={() => {
              setEditingDictItem(record);
              dictItemForm.setFieldsValue(record);
              setDictItemOpen(true);
            }}
          >
            {t("编辑")}
          </PermissionButton>
          <Popconfirm
            title={t("确认删除字典项？")}
            onConfirm={() => deleteDictItemMutation.mutate(record.id)}
          >
            <PermissionButton
              size="small"
              danger
              disabled={record.is_default}
              permission="system:dict:delete"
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
      title={t("系统设置")}
      subtitle={t("品牌、上传、安全配置和通用业务字典")}
      breadcrumb={[t("系统管理"), t("系统设置")]}
      icon={<ControlOutlined />}
    >
      <Tabs
        activeKey={activeTab}
        onChange={(tab) => setParams({ tab })}
        destroyInactiveTabPane
        items={[
          {
            key: "settings",
            label: t("系统配置"),
            children: (
              <Space direction="vertical" size="middle" className="full-width">
                <Space wrap>
                  <Input.Search
                    allowClear
                    placeholder={t("搜索配置键、名称")}
                    onSearch={(value) => {
                      setSettingPage(1);
                      setSettingKeyword(value);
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
                        permission: "system:setting:create",
                        onClick: () => {
                          setEditingSetting(null);
                          settingForm.resetFields();
                          settingForm.setFieldsValue({
                            value_type: "string",
                            is_public: false,
                            is_builtin: false,
                            is_encrypted: false,
                          });
                          setSettingOpen(true);
                        },
                      },
                    ]}
                  />
                </Space>
                <DataTable<SettingRecord>
                  columns={settingColumns}
                  pageSource={settingsQuery.pageSource}
                  dataSource={settingsQuery.data?.items ?? []}
                  loading={settingsQuery.isFetching}
                  pagination={{
                    current: settingPage,
                    pageSize: settingPageSize,
                    total: settingsQuery.data?.total ?? 0,
                    onChange: changeSettingPage,
                  }}
                />
              </Space>
            ),
          },
          {
            key: "project",
            label: t("项目配置"),
            children: <ProjectConfigPanel />,
          },
          {
            key: "mobile",
            label: t("手机端全屏"),
            children: <MobileFullscreenPanel />,
          },
          {
            key: "claurst",
            label: "Claurst",
            children: <ClaurstSettingsPanel />,
          },
          {
            key: "chat",
            label: t("在线聊天"),
            children: <ChatSettingsPanel />,
          },
          {
            key: "visibility",
            label: t("数据隔离"),
            children: <VisibilityPanel />,
          },
          {
            key: "connections",
            label: t("数据库连接"),
            children: <DatabaseSourcesPanel />,
          },
          {
            key: "primary",
            label: t("主数据库生命周期"),
            children: <PrimaryDatabasePanel />,
          },
          {
            key: "access",
            label: t("后台访问白名单"),
            children: <SecurityIpAccessPanel />,
          },
          {
            key: "cloudflare",
            label: "Cloudflare",
            children: (
              <Tabs
                activeKey={panel}
                items={networkTabs}
                destroyInactiveTabPane
                onChange={(panel) => setParams({ tab: "cloudflare", panel })}
              />
            ),
          },
          {
            key: "dicts",
            label: t("字典管理"),
            children: (
              <Space direction="vertical" size="middle" className="full-width">
                <CrudToolbar
                  actions={[
                    {
                      key: "create-type",
                      label: t("新增字典类型"),
                      icon: <PlusOutlined />,
                      primary: true,
                      permission: "system:dict:create",
                      onClick: () => {
                        setEditingDictType(null);
                        dictTypeForm.resetFields();
                        dictTypeForm.setFieldsValue({
                          enabled: true,
                          is_builtin: false,
                        });
                        setDictTypeOpen(true);
                      },
                    },
                    {
                      key: "create-item",
                      label: t("新增字典项"),
                      icon: <PlusOutlined />,
                      permission: "system:dict:create",
                      onClick: () => {
                        setEditingDictItem(null);
                        dictItemForm.resetFields();
                        dictItemForm.setFieldsValue({
                          dict_type_id: activeDictTypeId,
                          enabled: true,
                          is_default: false,
                        });
                        setDictItemOpen(true);
                      },
                    },
                  ]}
                />
                <DataTable<DictTypeRecord>
                  columns={dictTypeColumns}
                  pageSource={dictTypesQuery.pageSource}
                  dataSource={dictTypesQuery.data?.items ?? []}
                  loading={dictTypesQuery.isFetching}
                  rowClassName={(record) =>
                    record.id === activeDictTypeId ? "selected-list-item" : ""
                  }
                  pagination={{
                    current: dictPage,
                    pageSize: dictPageSize,
                    total: dictTypesQuery.data?.total ?? 0,
                    onChange: changeDictPage,
                  }}
                />
                <DataTable<DictItemRecord>
                  columns={dictItemColumns}
                  dataSource={dictItemsQuery.data ?? []}
                  loading={dictItemsQuery.isFetching}
                  pagination={false}
                />
              </Space>
            ),
          },
        ].filter((item) => permitted(item.key))}
      />
      <Modal
        title={editingSetting ? t("编辑配置") : t("新增配置")}
        open={settingOpen}
        onCancel={() => setSettingOpen(false)}
        onOk={() => settingForm.submit()}
        confirmLoading={saveSettingMutation.isPending}
      >
        <Form
          form={settingForm}
          layout="vertical"
          onFinish={(values) => saveSettingMutation.mutate(values)}
        >
          <Form.Item
            name="key"
            label={t("配置键")}
            rules={[{ required: true }]}
          >
            <Input />
          </Form.Item>
          <Form.Item name="name" label={t("名称")} rules={[{ required: true }]}>
            <Input />
          </Form.Item>
          <Form.Item
            name="group_key"
            label={t("分组")}
            rules={[{ required: true }]}
          >
            <Input />
          </Form.Item>
          <Form.Item
            name="value_type"
            label={t("值类型")}
            rules={[{ required: true }]}
          >
            <Select options={valueTypeOptions} />
          </Form.Item>
          <Form.Item
            name="value"
            label={t("配置值")}
            rules={[{ required: true }]}
          >
            <Input.TextArea rows={3} />
          </Form.Item>
          <Form.Item name="default_value" label={t("默认值")}>
            <Input />
          </Form.Item>
          <Form.Item name="description" label={t("说明")}>
            <Input.TextArea rows={2} />
          </Form.Item>
          <Form.Item name="sort_order" label={t("排序")}>
            <InputNumber className="full-width" />
          </Form.Item>
          <Space>
            <Form.Item name="is_public" valuePropName="checked">
              <Switch
                checkedChildren={t("公开")}
                unCheckedChildren={t("私有")}
              />
            </Form.Item>
            <Form.Item name="is_builtin" valuePropName="checked">
              <Switch
                checkedChildren={t("内置")}
                unCheckedChildren={t("自定义")}
              />
            </Form.Item>
            <Form.Item name="is_encrypted" valuePropName="checked">
              <Switch
                checkedChildren={t("加密")}
                unCheckedChildren={t("明文")}
              />
            </Form.Item>
          </Space>
        </Form>
      </Modal>
      <Modal
        title={editingDictType ? t("编辑字典类型") : t("新增字典类型")}
        open={dictTypeOpen}
        onCancel={() => setDictTypeOpen(false)}
        onOk={() => dictTypeForm.submit()}
        confirmLoading={saveDictTypeMutation.isPending}
      >
        <Form
          form={dictTypeForm}
          layout="vertical"
          onFinish={(values) => saveDictTypeMutation.mutate(values)}
        >
          <Form.Item name="code" label={t("编码")} rules={[{ required: true }]}>
            <Input />
          </Form.Item>
          <Form.Item name="name" label={t("名称")} rules={[{ required: true }]}>
            <Input />
          </Form.Item>
          <Form.Item name="description" label={t("说明")}>
            <Input.TextArea rows={2} />
          </Form.Item>
          <Form.Item name="sort_order" label={t("排序")}>
            <InputNumber className="full-width" />
          </Form.Item>
          <Space>
            <Form.Item name="enabled" valuePropName="checked">
              <Switch
                checkedChildren={t("启用")}
                unCheckedChildren={t("停用")}
              />
            </Form.Item>
            <Form.Item name="is_builtin" valuePropName="checked">
              <Switch
                checkedChildren={t("内置")}
                unCheckedChildren={t("自定义")}
              />
            </Form.Item>
          </Space>
        </Form>
      </Modal>
      <Modal
        title={editingDictItem ? t("编辑字典项") : t("新增字典项")}
        open={dictItemOpen}
        onCancel={() => setDictItemOpen(false)}
        onOk={() => dictItemForm.submit()}
        confirmLoading={saveDictItemMutation.isPending}
      >
        <Form
          form={dictItemForm}
          layout="vertical"
          onFinish={(values) => saveDictItemMutation.mutate(values)}
        >
          <Form.Item
            name="dict_type_id"
            label={t("字典类型")}
            rules={[{ required: true }]}
          >
            <Select
              options={(dictTypesQuery.data?.items ?? []).map((item) => ({
                value: item.id,
                label: `${item.name}（${item.code}）`,
              }))}
            />
          </Form.Item>
          <Form.Item
            name="label"
            label={t("标签")}
            rules={[{ required: true }]}
          >
            <Input />
          </Form.Item>
          <Form.Item name="value" label={t("值")} rules={[{ required: true }]}>
            <Input />
          </Form.Item>
          <Form.Item name="color" label={t("颜色")}>
            <Input />
          </Form.Item>
          <Form.Item name="extra" label={t("扩展 JSON")}>
            <Input.TextArea rows={2} />
          </Form.Item>
          <Form.Item name="sort_order" label={t("排序")}>
            <InputNumber className="full-width" />
          </Form.Item>
          <Space>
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

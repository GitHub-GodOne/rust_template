import { SaveOutlined } from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Card,
  Col,
  Input,
  InputNumber,
  Row,
  Select,
  Switch,
  Typography,
  message,
} from "antd";
import { useEffect } from "react";
import {
  type DdnsConfig,
  type SaveDdnsConfigParams,
  fetchDdnsConfig,
  saveDdnsConfig,
} from "../../../api/admin/ddns";
import { Form } from "../../../components/Form";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { reportError } from "../../../utils/diagnostics";
import { isValidManualIpv6 } from "../ddns/ipv6";

type FormValues = Omit<DdnsConfig, "token_configured" | "record_names"> & {
  api_token?: string;
  record_names: string[];
};

const splitRecordNames = (value: string) =>
  value
    .split(/[\s,，]+/)
    .map((name) => name.trim())
    .filter(Boolean);

const sourceOptions = [
  { value: "auto", label: t("自动（优先读取网卡，失败再外部查询）") },
  { value: "interface", label: t("仅读取本机网卡") },
  { value: "url", label: t("仅通过外部地址查询") },
  { value: "manual", label: t("手动指定固定地址") },
];

const ipv6Rule = {
  validator: (_: unknown, value?: string) =>
    !value?.trim() || isValidManualIpv6(value)
      ? Promise.resolve()
      : Promise.reject(new Error(t("请输入可用于解析的 IPv6 地址"))),
};

export function DdnsSettingsPanel() {
  const [form] = Form.useForm<FormValues>();
  const queryClient = useQueryClient();
  const canEdit = useAuthStore((s) => s.hasPermission("system:ddns:update"));
  const source = Form.useWatch("ipv6_source", form);
  const authMode = Form.useWatch("auth_mode", form);
  const configQuery = useQuery({
    queryKey: ["admin-ddns-config"],
    queryFn: fetchDdnsConfig,
  });

  useEffect(() => {
    if (configQuery.data) {
      form.setFieldsValue({
        ...configQuery.data,
        api_token: "",
        record_names: splitRecordNames(configQuery.data.record_names),
      });
    }
  }, [form, configQuery.data]);

  const saveMutation = useMutation({
    mutationFn: (values: FormValues) => {
      // Include fields hidden by the current address source as well.
      const all = { ...form.getFieldsValue(true), ...values } as FormValues;
      const payload: SaveDdnsConfigParams = {
        ...all,
        record_names: (all.record_names ?? []).join(","),
        api_token: all.api_token?.trim() || undefined,
      };
      return saveDdnsConfig(payload);
    },
    onSuccess: (config) => {
      message.success(t("配置已保存，下一次检测即生效"));
      queryClient.setQueryData(["admin-ddns-config"], config);
      form.setFieldValue("api_token", "");
      queryClient.invalidateQueries({ queryKey: ["admin-ddns-status"] });
      queryClient.invalidateQueries({ queryKey: ["admin-settings"] });
    },
    onError: (error) => reportError(error.message || t("保存失败"), error),
  });

  return (
    <Card className="admin-card" loading={configQuery.isPending}>
      <Form<FormValues>
        form={form}
        layout="vertical"
        disabled={!canEdit || !configQuery.isSuccess}
        onFinish={(values) => saveMutation.mutate(values)}
      >
        <Typography.Title level={5}>
          {t("共享 Cloudflare 认证")}
        </Typography.Title>
        <Form.Item
          name="auth_mode"
          label={t("Cloudflare 认证方式")}
          initialValue="api_token"
        >
          <Select
            options={[
              { value: "api_token", label: t("API Token（推荐）") },
              {
                value: "global_api_key",
                label: t("Global API Key + 账号邮箱"),
              },
            ]}
          />
        </Form.Item>
        {authMode === "global_api_key" && (
          <Form.Item
            name="api_email"
            label={t("Cloudflare 账号邮箱")}
            extra={t("必须是当前 Global API Key 所属账号的邮箱。")}
            rules={[
              {
                required: true,
                message: t("请填写 Cloudflare 账号邮箱"),
              },
              { type: "email", message: t("请输入有效邮箱") },
            ]}
          >
            <Input autoComplete="email" placeholder="name@example.com" />
          </Form.Item>
        )}
        <Form.Item
          name="api_token"
          label={
            authMode === "global_api_key"
              ? "Cloudflare Global API Key"
              : "Cloudflare API Token"
          }
          extra={
            authMode === "global_api_key"
              ? t(
                  "填写 Global API Key，不能使用 Origin CA Key。保存后不回显，留空保留已存密钥。",
                )
              : t(
                  "填写 API Token（不能使用 Global API Key）。需要目标域名的 Zone.DNS 编辑权限；自动查找 Zone 还需 Zone.Zone 读取权限。留空保留已存 Token。",
                )
          }
        >
          <Input.Password
            autoComplete="new-password"
            placeholder={
              configQuery.data?.token_configured
                ? t("已配置（留空保持不变）")
                : t("未配置")
            }
          />
        </Form.Item>
        <Form.Item
          name="api_base"
          label={t("Cloudflare API 地址")}
          extra={t("一般无需修改")}
        >
          <Input placeholder="https://api.cloudflare.com/client/v4" />
        </Form.Item>
        <Typography.Title level={5}>{t("IPv6 动态解析")}</Typography.Title>
        <Row gutter={16}>
          <Col xs={12} md={8}>
            <Form.Item name="enabled" label={t("启用")} valuePropName="checked">
              <Switch />
            </Form.Item>
          </Col>
          <Col xs={12} md={8}>
            <Form.Item
              name="proxied"
              label={t("Cloudflare 代理")}
              valuePropName="checked"
              tooltip={t("直连 IPv6 访问时请保持关闭")}
            >
              <Switch />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item
              name="ttl"
              label={t("TTL（秒）")}
              tooltip={t("1 表示自动，也可填 60 到 86400")}
              rules={[
                {
                  validator: (_, value: number) =>
                    value === 1 || (value >= 60 && value <= 86_400)
                      ? Promise.resolve()
                      : Promise.reject(
                          new Error(t("填写 1 或 60 到 86400 之间的整数")),
                        ),
                },
              ]}
            >
              <InputNumber precision={0} className="full-width" />
            </Form.Item>
          </Col>
        </Row>
        <Form.Item
          name="record_names"
          label={t("解析域名")}
          extra={t(
            "可填写多个完整域名，回车、逗号或空格分隔，例如 home.example.com、nas.example.com；跨多个 Zone 时请把 Zone ID 留空",
          )}
        >
          <Select
            mode="tags"
            open={false}
            suffixIcon={null}
            tokenSeparators={[",", "，", " "]}
            placeholder="home.example.com, nas.example.com"
          />
        </Form.Item>
        <Form.Item
          name="zone_id"
          label="Zone ID"
          extra={t("留空时根据域名自动查找")}
        >
          <Input placeholder={t("自动查找")} />
        </Form.Item>
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item name="ipv6_source" label={t("IPv6 获取方式")}>
              <Select options={sourceOptions} />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item
              name="check_interval_seconds"
              label={t("检测间隔（秒）")}
              rules={[
                {
                  type: "number",
                  min: 30,
                  max: 86_400,
                  message: t("30 到 86400 秒"),
                },
              ]}
            >
              <InputNumber precision={0} className="full-width" />
            </Form.Item>
          </Col>
        </Row>
        {source === "manual" ? (
          <Form.Item
            name="manual_ipv6"
            label={t("手动指定 IPv6")}
            extra={t(
              "每次检测都会把这个地址同步到域名；也支持 fd00::/8 内网地址",
            )}
            rules={[
              { required: true, message: t("请填写 IPv6 地址") },
              ipv6Rule,
            ]}
          >
            <Input placeholder="2409:8a1e:1234::1" />
          </Form.Item>
        ) : (
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item
                name="interface_name"
                label={t("指定网卡")}
                extra={t("如 eth0、en0、以太网；留空自动选择稳定的公网地址")}
              >
                <Input placeholder={t("自动选择")} />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item
                name="ipv6_lookup_url"
                label={t("IPv6 查询地址")}
                extra={t("返回纯文本 IPv6 的地址")}
              >
                <Input placeholder="https://api6.ipify.org" />
              </Form.Item>
            </Col>
          </Row>
        )}
        <PermissionButton
          type="primary"
          htmlType="submit"
          icon={<SaveOutlined />}
          permission="system:ddns:update"
          loading={saveMutation.isPending}
        >
          {t("保存配置")}
        </PermissionButton>
      </Form>
    </Card>
  );
}

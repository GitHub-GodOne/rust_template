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
  message,
} from "antd";
import { useEffect } from "react";
import {
  type SaveCertificateSettingsParams,
  fetchCertificateSettings,
  saveCertificateSettings,
} from "../../../api/admin/certificates";
import { Form } from "../../../components/Form";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { reportError } from "../../../utils/diagnostics";
import "../certificates/certificates.css";

export function CertificateSettingsPanel() {
  const { data: settings } = useQuery({
    queryKey: ["admin-certificate-settings"],
    queryFn: fetchCertificateSettings,
  });

  const [form] = Form.useForm<
    SaveCertificateSettingsParams & { dedicated?: boolean }
  >();
  const queryClient = useQueryClient();
  const canEdit = useAuthStore((state) =>
    state.hasPermission("system:certificate:update"),
  );
  const dedicated = Form.useWatch("dedicated", form);
  const authMode = Form.useWatch("cloudflare_auth_mode", form);

  useEffect(() => {
    if (settings) {
      form.setFieldsValue({
        ...settings,
        dedicated: !settings.uses_ddns_credentials,
        cloudflare_api_token: "",
      });
    }
  }, [form, settings]);

  const saveMutation = useMutation({
    mutationFn: ({
      dedicated,
      cloudflare_api_token,
      cloudflare_api_base,
      cloudflare_auth_mode,
      cloudflare_api_email,
      ...values
    }: SaveCertificateSettingsParams & { dedicated?: boolean }) =>
      saveCertificateSettings({
        ...values,
        cloudflare_api_token: dedicated
          ? cloudflare_api_token?.trim() || undefined
          : "",
        cloudflare_api_base: dedicated ? cloudflare_api_base : "",
        ...(dedicated ? { cloudflare_auth_mode, cloudflare_api_email } : {}),
      }),
    onSuccess: (saved) => {
      message.success(t("设置已保存"));
      queryClient.setQueryData(["admin-certificate-settings"], saved);
      form.setFieldValue("cloudflare_api_token", "");
      queryClient.invalidateQueries({ queryKey: ["admin-domain-mappings"] });
    },
    onError: (error) => reportError(error.message || t("保存设置失败"), error),
  });

  return (
    <Form
      form={form}
      layout="vertical"
      requiredMark={false}
      disabled={!settings || !canEdit}
      onFinish={(values) => saveMutation.mutate(values)}
      className="cert-settings"
    >
      <Row gutter={[16, 0]}>
        <Col xs={24} lg={12}>
          <Card size="small" title={t("证书申请（Let's Encrypt）")}>
            <Form.Item
              name="acme_email"
              label={t("联系邮箱")}
              extra={t("用于接收证书到期等通知，可留空")}
            >
              <Input placeholder="ops@example.com" />
            </Form.Item>
            <Form.Item name="acme_directory" label={t("证书环境")}>
              <Select
                options={[
                  { value: "production", label: t("正式环境（浏览器信任）") },
                  {
                    value: "staging",
                    label: t("测试环境（不受信任，用于调试，不占额度）"),
                  },
                ]}
              />
            </Form.Item>
            <div className="cert-form-grid">
              <Form.Item name="renew_before_days" label={t("提前续签（天）")}>
                <InputNumber min={1} max={60} className="full-width" />
              </Form.Item>
              <Form.Item
                name="propagation_timeout_seconds"
                label={t("DNS 生效等待（秒）")}
              >
                <InputNumber min={0} max={600} className="full-width" />
              </Form.Item>
            </div>
            <Form.Item
              name="ipv4_lookup_url"
              label={t("公网 IPv4 查询地址")}
              extra={t(
                "IPv4 解析选择自动时使用；IPv6 沿用「IPv6 动态解析」的检测方式",
              )}
            >
              <Input placeholder="https://api.ipify.org" />
            </Form.Item>
          </Card>
        </Col>
        <Col xs={24} lg={12}>
          <Card size="small" title="Cloudflare">
            <Form.Item
              name="dedicated"
              valuePropName="checked"
              label={t("使用证书专用凭据")}
              extra={t("关闭后，证书申请和域名映射使用共享 Cloudflare 认证。")}
            >
              <Switch />
            </Form.Item>
            {dedicated && (
              <>
                <Form.Item name="cloudflare_auth_mode" label={t("认证方式")}>
                  <Select
                    options={[
                      { value: "api_token", label: t("API Token（推荐）") },
                      { value: "global_api_key", label: "Global API Key" },
                    ]}
                  />
                </Form.Item>
                <Form.Item
                  name="cloudflare_api_token"
                  rules={[
                    {
                      required: !settings?.cloudflare_api_token_set,
                      whitespace: true,
                      message: t("请填写证书专用凭据"),
                    },
                  ]}
                  label={
                    authMode === "global_api_key"
                      ? "Global API Key"
                      : "API Token"
                  }
                  extra={t(
                    "需要权限：Zone · DNS · Edit；使用隧道还需 Account · Cloudflare Tunnel · Edit",
                  )}
                >
                  <Input.Password
                    autoComplete="new-password"
                    placeholder={
                      settings?.cloudflare_api_token_set
                        ? t("已设置，留空保持不变")
                        : t("请填写证书专用凭据")
                    }
                  />
                </Form.Item>
                {authMode === "global_api_key" ? (
                  <Form.Item
                    name="cloudflare_api_email"
                    label={t("Cloudflare 账号邮箱")}
                  >
                    <Input />
                  </Form.Item>
                ) : null}
                <Form.Item
                  name="cloudflare_api_base"
                  label={t("API 地址（高级）")}
                >
                  <Input placeholder="https://api.cloudflare.com/client/v4" />
                </Form.Item>
              </>
            )}
            <Form.Item
              name="cloudflare_account_id"
              label="Account ID"
              extra={t(
                "使用 Cloudflare Tunnel 时必填，可在 Cloudflare 控制台右侧找到",
              )}
            >
              <Input placeholder="0123456789abcdef0123456789abcdef" />
            </Form.Item>
            <div className="cert-form-grid">
              <Form.Item name="tunnel_name" label={t("隧道名称")}>
                <Input placeholder={t("默认 gpt-images-主机名")} />
              </Form.Item>
              <Form.Item
                name="cloudflared_path"
                label={t("cloudflared 路径")}
                extra={t("留空则自动在 PATH 中查找")}
              >
                <Input placeholder="/usr/local/bin/cloudflared" />
              </Form.Item>
            </div>
          </Card>
        </Col>
      </Row>
      <div className="cert-settings-actions">
        <PermissionButton
          permission="system:certificate:update"
          type="primary"
          htmlType="submit"
          icon={<SaveOutlined />}
          loading={saveMutation.isPending}
        >
          {t("保存设置")}
        </PermissionButton>
      </div>
    </Form>
  );
}

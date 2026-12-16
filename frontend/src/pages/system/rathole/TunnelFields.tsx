import { Alert, Button, Input, InputNumber, Radio, Space } from "antd";
import { Form } from "../../../components/Form";
import { t } from "../../../i18n";
import { AvailablePortSelect } from "./AvailablePortSelect";
import { maxPorts, validHost } from "./tunnelForm";

function port() {
  return (
    <InputNumber min={1} max={65535} precision={0} style={{ width: "100%" }} />
  );
}

export function TunnelInputs({ server }: { server: boolean }) {
  const form = Form.useFormInstance();
  const fromPool = Form.useWatch("portSource", form) === "pool" && !server;
  const first = Form.useWatch("firstPort", form);
  const last = Form.useWatch("lastPort", form);
  const hostRules = [
    { required: true },
    {
      validator: (_: unknown, value?: string) =>
        !value || validHost(value, server)
          ? Promise.resolve()
          : Promise.reject(
              new Error(
                server ? t("请输入监听 IP") : t("请输入 IP 或域名，不含端口"),
              ),
            ),
    },
  ];
  return (
    <>
      <Alert
        showIcon
        type="info"
        style={{ marginBottom: 16 }}
        message={
          server
            ? t(
                "服务端只需设置一次。客户端可用同一令牌选择范围内的端口，每个端口只分配给一个客户端。",
              )
            : t(
                "填写服务端地址和令牌，选择已授权的协议与端口。保存后自动连接。",
              )
        }
      />
      <div className="tunnel-grid">
        <Form.Item
          name="controlHost"
          label={server ? t("控制监听 IP") : t("服务端地址")}
          rules={hostRules}
        >
          <Input placeholder={server ? "0.0.0.0" : "example.com"} />
        </Form.Item>
        <Form.Item
          name="controlPort"
          label={t("控制端口")}
          rules={[{ required: true }]}
        >
          {port()}
        </Form.Item>
        <Form.Item label={t("连接令牌")} required>
          <Space.Compact block>
            <Form.Item
              name="token"
              noStyle
              rules={[
                { required: true, whitespace: true },
                {
                  pattern: /^[^\p{Cc}]+$/u,
                  message: t("令牌不能包含控制字符"),
                },
                ...(server
                  ? [{ min: 16, message: t("请使用至少 16 位的令牌") }]
                  : []),
              ]}
            >
              <Input.Password autoComplete="new-password" />
            </Form.Item>
            {server && (
              <Button
                onClick={() => {
                  const bytes = crypto.getRandomValues(new Uint8Array(24));
                  form.setFieldValue(
                    "token",
                    Array.from(bytes, (b) =>
                      b.toString(16).padStart(2, "0"),
                    ).join(""),
                  );
                }}
              >
                {t("生成令牌")}
              </Button>
            )}
          </Space.Compact>
        </Form.Item>
        <Form.Item
          name="protocol"
          label={t("转发协议")}
          rules={[{ required: true }]}
        >
          <Radio.Group
            optionType="button"
            options={[
              { value: "tcp", label: "TCP" },
              { value: "udp", label: "UDP" },
            ]}
          />
        </Form.Item>
        <Form.Item
          name="mappingHost"
          label={server ? t("映射监听 IP") : t("内网服务地址")}
          rules={hostRules}
          extra={
            server
              ? t("127.0.0.1 仅本机可访问，0.0.0.0 监听所有 IPv4 网卡。")
              : undefined
          }
        >
          <Input placeholder="127.0.0.1" />
        </Form.Item>
        {!server && (
          <Form.Item
            name="localPort"
            label={t("内网服务端口")}
            rules={[{ required: true }]}
          >
            {port()}
          </Form.Item>
        )}
        {!server && (
          <Form.Item name="portSource" label={t("端口来源")}>
            <Radio.Group
              optionType="button"
              options={[
                { value: "pool", label: t("选择空闲端口") },
                { value: "manual", label: t("手动填写") },
              ]}
            />
          </Form.Item>
        )}
        <Form.Item
          name="firstPort"
          label={server ? t("起始映射端口") : t("服务端映射端口")}
          dependencies={["protocol", "controlPort", "lastPort"]}
          rules={[
            { required: true },
            {
              validator: (_, value?: number) => {
                const control = form.getFieldValue("controlPort");
                if (
                  value &&
                  form.getFieldValue("protocol") === "tcp" &&
                  value <= control &&
                  control <=
                    (server ? (form.getFieldValue("lastPort") ?? value) : value)
                )
                  return Promise.reject(
                    new Error(t("映射端口不能占用控制端口")),
                  );
                return Promise.resolve();
              },
            },
          ]}
        >
          {fromPool ? <AvailablePortSelect /> : port()}
        </Form.Item>
        {server && (
          <Form.Item
            name="lastPort"
            label={t("结束映射端口")}
            extra={t("留空仅授权一个端口，最多连续授权 {0} 个端口。", maxPorts)}
            dependencies={["firstPort"]}
            rules={[
              {
                validator: (_, value?: number) =>
                  !value ||
                  (form.getFieldValue("firstPort") <= value &&
                    value - form.getFieldValue("firstPort") < maxPorts)
                    ? Promise.resolve()
                    : Promise.reject(new Error(t("请检查端口范围"))),
              },
            ]}
          >
            {port()}
          </Form.Item>
        )}
        {(!server || !last || last === first) && (
          <Form.Item
            hidden={fromPool}
            name="serviceName"
            label={t("兼容已有服务名（可选）")}
            extra={t("使用端口池时留空，仅连接已有 TOML 服务时填写。")}
            rules={[
              {
                pattern: /^[a-zA-Z0-9_-]+$/,
                message: t("仅支持字母、数字、下划线和短横线"),
              },
            ]}
          >
            <Input maxLength={80} placeholder={t("自动匹配")} />
          </Form.Item>
        )}
      </div>
    </>
  );
}

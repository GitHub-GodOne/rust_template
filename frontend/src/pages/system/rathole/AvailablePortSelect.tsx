import { ReloadOutlined } from "@ant-design/icons";
import { Button, Select, Space, Spin } from "antd";
import { useEffect, useRef, useState } from "react";
import {
  type AvailablePort,
  fetchAvailablePorts,
} from "../../../api/admin/rathole";
import { Form } from "../../../components/Form";
import { t } from "../../../i18n";

type Props = {
  id?: string;
  value?: number;
  onChange?: (port?: number) => void;
};

export function AvailablePortSelect({ id, value, onChange }: Props) {
  const form = Form.useFormInstance();
  const host = Form.useWatch("controlHost", form);
  const control = Form.useWatch("controlPort", form);
  const protocol = Form.useWatch("protocol", form);
  const token = Form.useWatch("token", form);
  const service = Form.useWatch("serviceName", form);
  const revision = useRef(0);
  const [ports, setPorts] = useState<AvailablePort[]>([]);
  const [status, setStatus] = useState<"idle" | "loading" | "ready" | "error">(
    "idle",
  );

  // Never cache credentials in a query key. Invalidate even an in-flight
  // response when the operator changes the target, token or protocol.
  // biome-ignore lint/correctness/useExhaustiveDependencies: these four fields define the lifetime of a port list
  useEffect(() => {
    setPorts([]);
    setStatus("idle");
    return () => {
      revision.current++;
    };
  }, [host, control, token, protocol]);

  function select(entry?: AvailablePort) {
    const customName = entry && entry.service !== `${protocol}_${entry.port}`;
    form.setFieldValue("serviceName", customName ? entry.service : "");
    onChange?.(entry?.port);
  }

  const selectedName = value ? service || `${protocol}_${value}` : undefined;
  async function refresh() {
    const request = ++revision.current;
    try {
      await form.validateFields([
        "controlHost",
        "controlPort",
        "token",
        "protocol",
      ]);
    } catch {
      return;
    }
    if (request !== revision.current) return;
    setStatus("loading");
    try {
      const result = await fetchAvailablePorts({
        host: host.trim(),
        control_port: control,
        token,
        protocol,
      });
      if (request !== revision.current) return;
      setPorts(result);
      setStatus("ready");
      if (
        value &&
        !result.some((p) => p.port === value && p.service === selectedName)
      ) {
        select();
      }
    } catch {
      if (request !== revision.current) return;
      setPorts([]);
      setStatus("error");
    }
  }

  const loading = status === "loading";
  return (
    <Space.Compact block>
      <Select
        id={id}
        style={{ width: "100%" }}
        showSearch
        optionFilterProp="label"
        value={selectedName}
        placeholder={t("选择空闲端口")}
        loading={loading}
        onOpenChange={(open) => {
          if (open && !loading) void refresh();
        }}
        onChange={(name) => select(ports.find((p) => p.service === name))}
        options={
          loading
            ? []
            : ports.map((p) => ({
                value: p.service,
                label:
                  p.service === `${protocol}_${p.port}`
                    ? String(p.port)
                    : `${p.port} · ${p.service}`,
              }))
        }
        notFoundContent={
          loading ? (
            <Space>
              <Spin size="small" />
              {t("正在查询空闲端口")}
            </Space>
          ) : status === "idle" ? (
            t("请先填写服务端地址、控制端口和令牌")
          ) : status === "error" ? (
            t("查询失败，请重试或手动填写")
          ) : (
            t("此协议下没有可用端口")
          )
        }
      />
      <Button
        icon={<ReloadOutlined />}
        aria-label={t("刷新空闲端口")}
        title={t("刷新空闲端口")}
        loading={loading}
        onClick={() => void refresh()}
      />
    </Space.Compact>
  );
}

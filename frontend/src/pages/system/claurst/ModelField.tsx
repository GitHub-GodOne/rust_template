import { ReloadOutlined } from "@ant-design/icons";
import { AutoComplete, Button, Form, Spin, Tooltip } from "antd";
import { useEffect, useMemo, useState } from "react";
import {
  type Model,
  type ModelConnection,
  discoverModels,
} from "../../../api/admin/claurst";
import { t } from "../../../i18n";

const empty: Model[] = [];
// Keep credentials outside the React Query cache and cancel stale searches.
export function ModelField({
  provider = "",
  api_base = "",
  api_key = "",
  saved_bot_key = false,
  saved_workbench_key = false,
  name = "model",
  fallback = empty,
  required = false,
}: Partial<ModelConnection> & {
  fallback?: Model[];
  required?: boolean;
  name?: string | string[];
}) {
  const [items, setItems] = useState<Model[]>();
  const [busy, setBusy] = useState(false);
  // AutoComplete uses the selected value as its search text. A saved model
  // should not narrow the list until the operator actually starts typing.
  const [searching, setSearching] = useState(false);
  const [failure, setFailure] = useState("");
  const [retry, setRetry] = useState(0);
  const url = (api_base ?? "").trim();
  const secret = (api_key ?? "").trim();
  useEffect(() => {
    setItems(undefined);
    setFailure("");
    setBusy(false);
    if (
      !/^https?:\/\/[^/\s]+/i.test(url) ||
      (!secret && !saved_bot_key && !saved_workbench_key && !retry)
    )
      return;
    const controller = new AbortController();
    setBusy(true);
    const timer = window.setTimeout(() => {
      discoverModels(
        {
          provider,
          api_base: url,
          api_key: secret,
          saved_bot_key,
          saved_workbench_key,
        },
        controller.signal,
      )
        .then((list) => {
          if (!controller.signal.aborted) setItems(list);
        })
        .catch(() => {
          if (!controller.signal.aborted)
            setFailure(
              t("获取模型失败，请检查地址、提供商和密钥，或手动输入模型 ID"),
            );
        })
        .finally(() => {
          if (!controller.signal.aborted) setBusy(false);
        });
    }, 650);
    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [url, secret, provider, retry, saved_bot_key, saved_workbench_key]);
  const choices = useMemo(
    () =>
      (
        items ?? fallback.filter((m) => !provider || m.provider_id === provider)
      ).map((m) => ({
        value: m.id,
        label: [m.name, m.id !== m.name ? m.id : "", m.provider_id]
          .filter(Boolean)
          .join(" · "),
        key: `${m.provider_id}/${m.id}`,
      })),
    [items, fallback, provider],
  );
  const refresh = (
    <Tooltip title={t("重新拉取模型")}>
      <Button
        type="text"
        size="small"
        aria-label={t("重新拉取模型")}
        disabled={!url || busy}
        onClick={() => setRetry((r) => r + 1)}
        icon={<ReloadOutlined spin={busy} />}
      />
    </Tooltip>
  );
  return (
    <Form.Item
      name={name}
      label={
        <>
          {t("模型")}
          {refresh}
        </>
      }
      rules={[{ required, whitespace: true, message: t("搜索或输入模型 ID") }]}
      validateStatus={failure ? "warning" : undefined}
      extra={
        failure ||
        (busy ? (
          <Spin size="small" />
        ) : items ? (
          t("已加载 {0} 个模型", items.length)
        ) : null)
      }
    >
      <AutoComplete
        allowClear
        options={choices}
        onSearch={(text) => setSearching(Boolean(text))}
        onSelect={() => setSearching(false)}
        onBlur={() => setSearching(false)}
        virtual
        placeholder={t("搜索或输入模型 ID")}
        filterOption={(v, o) =>
          !searching ||
          `${o?.label} ${o?.value}`.toLowerCase().includes(v.toLowerCase())
        }
      />
    </Form.Item>
  );
}

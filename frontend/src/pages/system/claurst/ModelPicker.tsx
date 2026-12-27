import { useQuery } from "@tanstack/react-query";
import { Select } from "antd";
import { useMemo, useState } from "react";
import {
  type WorkbenchConnection,
  discoverModels,
  models,
} from "../../../api/admin/claurst";
import { t } from "../../../i18n";
import type { ModelChoice } from "./useWorkbenchSettings";
export function modelSource(connection?: WorkbenchConnection | null) {
  return connection
    ? JSON.stringify([connection.provider, connection.api_base])
    : "local";
}
export function ModelPicker({
  pid,
  connection,
  choice,
  busy,
  onChange,
}: {
  pid: string;
  connection?: WorkbenchConnection | null;
  choice?: ModelChoice | null;
  busy: boolean;
  onChange: (next: ModelChoice) => void;
}) {
  const [open, setOpen] = useState(false);
  const source = modelSource(connection);
  const list = useQuery({
    queryKey: ["claurst", pid, "models", source],
    queryFn: ({ signal }) =>
      connection
        ? discoverModels(
            {
              provider: connection.provider,
              api_base: connection.api_base,
              saved_workbench_key: true,
            },
            signal,
          )
        : models(),
    enabled: open,
    staleTime: 300000,
    retry: false,
  });
  const options = useMemo(() => {
    const map = new Map<
      string,
      { label: string; value: string; model: string; provider: string }
    >();
    const add = (model: string, provider = "", label = model) => {
      const value = JSON.stringify([provider, model]);
      if (!map.has(value)) map.set(value, { label, value, model, provider });
    };
    if (connection?.model) add(connection.model);
    if (choice?.model) add(choice.model, choice.provider);
    for (const m of list.data ?? [])
      add(
        m.id,
        connection ? "" : m.provider_id,
        connection ? m.id : `${m.id} · ${m.provider_id}`,
      );
    return [...map.values()];
  }, [connection, choice, list.data]);
  const model = choice?.model || connection?.model;
  return (
    <Select
      className="cl-model"
      aria-label={t("模型")}
      variant="borderless"
      showSearch
      optionFilterProp="label"
      virtual
      popupMatchSelectWidth={Math.min(340, window.innerWidth - 32)}
      placement="topRight"
      onDropdownVisibleChange={setOpen}
      value={
        model ? JSON.stringify([choice?.provider ?? "", model]) : undefined
      }
      disabled={busy}
      loading={list.isFetching}
      options={options}
      placeholder={t("默认模型")}
      notFoundContent={
        list.isFetching
          ? t("加载中")
          : list.isError
            ? t("获取模型失败，请检查地址、提供商和密钥，或手动输入模型 ID")
            : t("暂无数据")
      }
      onChange={(_, item) => {
        if (item && !Array.isArray(item))
          onChange({
            model: item.model,
            provider: item.provider,
            connection: source,
          });
      }}
    />
  );
}

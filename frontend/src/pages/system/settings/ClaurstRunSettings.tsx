import {
  Checkbox,
  Collapse,
  Form,
  Input,
  InputNumber,
  Select,
  Typography,
} from "antd";
import type { Workspace } from "../../../api/admin/claurst";
import { t } from "../../../i18n";
import { toolRules } from "../claurst/protocol";
const switches = [
  "verbose",
  "no-claude-md",
  "no-auto-compact",
  "auto-commits",
  "trust-project-mcp",
  "disable-slash-commands",
  "bare",
];
function ToolPicker({
  id,
  tools,
  value,
  onChange,
  disabledRules,
}: {
  id?: string;
  tools: string[];
  value?: string;
  onChange?: (value: string) => void;
  disabledRules: string[];
}) {
  return (
    <Select
      id={id}
      mode="tags"
      showSearch
      allowClear
      maxTagCount="responsive"
      popupMatchSelectWidth
      placeholder={t("选择工具或输入自定义规则")}
      value={toolRules(value)}
      options={tools.map((tool) => ({
        value: tool,
        disabled: disabledRules.includes(tool),
      }))}
      onChange={(items: string[]) =>
        onChange?.(toolRules(items.join(",")).join(","))
      }
    />
  );
}

const groupFields = (
  tools: string[],
  allowed: string,
  denied: string,
  searchProvider?: string,
  webSearch = true,
  webRead = true,
) => {
  const field = (key: string, label: string, child = <Input allowClear />) => (
    <Form.Item
      key={key}
      name={["extras", key]}
      label={label}
      tooltip={`--${key}`}
    >
      {child}
    </Form.Item>
  );
  return [
    {
      key: "limits",
      label: t("思考与预算"),
      children: (
        <div className="cl-fields">
          {field(
            "max-turns",
            t("最大轮数"),
            <InputNumber min={1} precision={0} />,
          )}
          {field(
            "max-tokens",
            "Max tokens",
            <InputNumber min={1} precision={0} />,
          )}
          {field(
            "thinking",
            t("思考预算"),
            <InputNumber min={0} precision={0} />,
          )}
          {field(
            "max-budget-usd",
            t("费用上限（美元）"),
            <InputNumber min={0} />,
          )}
          {field("fallback-model", t("备用模型"))}
          {field("agent", t("智能体"))}
        </div>
      ),
    },
    {
      key: "system",
      label: t("系统提示词与输出"),
      children: (
        <>
          {field("system-prompt", t("系统提示词"), <Input.TextArea rows={3} />)}
          {field(
            "append-system-prompt",
            t("追加提示词"),
            <Input.TextArea rows={2} />,
          )}
          {field("system-prompt-file", t("系统提示词文件"))}
          {field("prefill", "Prefill")}
          {field(
            "json-schema",
            "JSON Schema · --print",
            <Input.TextArea rows={3} />,
          )}
        </>
      ),
    },
    {
      key: "tools",
      label: t("工具与工作目录"),
      children: (
        <>
          {field("mcp-config", t("MCP 配置文件"))}
          {field(
            "add-dir",
            t("附加目录，每行一个"),
            <Input.TextArea rows={2} />,
          )}
          {field(
            "allowed-tools",
            t("允许的工具"),
            <ToolPicker tools={tools} disabledRules={toolRules(denied)} />,
          )}
          {field(
            "disallowed-tools",
            t("禁用的工具"),
            <ToolPicker tools={tools} disabledRules={toolRules(allowed)} />,
          )}
          {searchProvider && (
            <Typography.Paragraph type="secondary">
              WebSearch ·{" "}
              {webSearch
                ? searchProvider === "百度"
                  ? t("百度")
                  : searchProvider
                : t("已禁用")}
              <br />
              WebFetch · {webRead ? t("读取指定网址") : t("已禁用")}
            </Typography.Paragraph>
          )}
          {field("betas", "Betas")}
          {field("workload", "Workload")}
          {switches.map((key) => (
            <Form.Item
              key={key}
              name={["extras", key]}
              valuePropName="checked"
              style={{ marginBottom: 6 }}
            >
              <Checkbox>--{key}</Checkbox>
            </Form.Item>
          ))}
        </>
      ),
    },
  ];
};

export function ClaurstRunSettings({ details }: { details: Workspace }) {
  const form = Form.useFormInstance();
  const allowed = Form.useWatch(["extras", "allowed-tools"], {
    form,
    preserve: true,
  });
  const denied = Form.useWatch(["extras", "disallowed-tools"], {
    form,
    preserve: true,
  });
  return (
    <Collapse
      items={groupFields(
        details.tools,
        String(allowed ?? ""),
        String(denied ?? ""),
        details.search_provider,
        details.web_search,
        details.web_read,
      )}
    />
  );
}

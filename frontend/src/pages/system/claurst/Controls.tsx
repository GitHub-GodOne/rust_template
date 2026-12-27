import { ArrowUpOutlined, SearchOutlined } from "@ant-design/icons";
import { Input, Modal, Segmented, Typography } from "antd";
import { useMemo, useState } from "react";
import { t } from "../../../i18n";
import catalog from "./catalog.json";

export function Mark({ small = false }: { small?: boolean }) {
  return (
    <svg
      aria-hidden="true"
      className="cl-mark"
      width={small ? 24 : 42}
      height={small ? 24 : 42}
      viewBox="0 0 48 48"
      fill="none"
    >
      {Array.from({ length: 14 }, (_, i) => (
        <path
          key={String(i * 26)}
          d={
            i % 3 === 0
              ? "M24 2 L26 19 L22 20 Z"
              : "M22 5 L25 3 L26 20 L23 21 Z"
          }
          transform={`rotate(${(i * 360) / 14} 24 24)`}
          fill="currentColor"
        />
      ))}
      <circle cx="24" cy="24" r="6" fill="currentColor" />
    </svg>
  );
}

export function CommandPalette({
  initial,
  close,
  choose,
}: {
  initial: string;
  close: () => void;
  choose: (v: string, cli: boolean) => void;
}) {
  const [filter, setFilter] = useState(initial);
  const [kind, setKind] = useState("slash");
  const items = useMemo(() => {
    const needle = filter.trim().toLowerCase().replace(/^\//, "");
    const list =
      kind === "slash"
        ? catalog.commands.map((c) => ({
            value: `/${c.name}`,
            hint: [
              c.help || c.group,
              ...c.aliases.map((alias) => `/${alias}`),
            ].join(" · "),
            cli: false,
          }))
        : kind === "cli"
          ? catalog.cli.map((c) => ({
              value: c.name,
              hint: c.usage,
              cli: true,
            }))
          : catalog.args.map((name) => ({
              value: `--${name}`,
              hint: "claurst --help",
              cli: true,
            }));
    return list.filter((item) =>
      `${item.value} ${item.hint}`.toLowerCase().includes(needle),
    );
  }, [filter, kind]);
  return (
    <Modal
      open
      title={t("命令面板")}
      onCancel={close}
      footer={null}
      width={620}
    >
      <Input
        size="large"
        autoFocus
        allowClear
        prefix={<SearchOutlined />}
        placeholder={t("搜索命令或参数")}
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        onPressEnter={() => {
          if (items[0]) choose(items[0].value, items[0].cli);
        }}
      />
      <Segmented
        style={{ marginBlock: 12 }}
        options={[
          { label: t("斜杠命令"), value: "slash" },
          { label: t("命令行"), value: "cli" },
          { label: t("启动参数"), value: "args" },
        ]}
        value={kind}
        onChange={(k) => {
          setKind(k);
          setFilter("");
        }}
      />
      <div className="cl-palette">
        {items.map((item) => (
          <button
            type="button"
            key={item.value}
            onClick={() => choose(item.value, item.cli)}
          >
            <code>{item.value}</code>
            <span>{item.hint}</span>
            <ArrowUpOutlined />
          </button>
        ))}
        {!items.length && (
          <Typography.Text type="secondary">
            {t("没有匹配的命令")}
          </Typography.Text>
        )}
      </div>
    </Modal>
  );
}

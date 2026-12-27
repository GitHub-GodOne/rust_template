import {
  CopyOutlined,
  MoreOutlined,
  PaperClipOutlined,
} from "@ant-design/icons";
import { Button, Dropdown, Typography } from "antd";
import { memo } from "react";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { t } from "../../../i18n";
import { Mark } from "./Controls";
import { type Card, type Decision, workspaceAttachments } from "./protocol";
const plugins = [remarkGfm];

export const Message = memo(function Message({
  item,
  openFile,
}: { item: Card; openFile?: (path: string) => void }) {
  const { role, text } = item;
  if (role === "tool" || role === "thinking")
    return (
      <details className={item.failed ? "cl-tool cl-fail" : "cl-tool"}>
        <summary>{role === "thinking" ? t("思考过程") : item.title}</summary>
        <pre>{text}</pre>
      </details>
    );
  if (role === "notice" || role === "error")
    return (
      <div className={role === "error" ? "cl-fail" : "cl-notice"}>{text}</div>
    );
  const attachments = role === "user" ? workspaceAttachments(text) : undefined;
  return (
    <article className={`cl-message cl-${role}`}>
      {role === "assistant" && <Mark small />}
      <div>
        {item.images?.map((src, index) => (
          <img key={`${src.slice(-32)}-${index}`} src={src} alt={t("附件")} />
        ))}
        {attachments ? (
          <>
            {attachments.prompt}
            {attachments.files.map(({ path, name }) => (
              <button
                key={path}
                className="cl-file-link"
                type="button"
                title={path}
                disabled={!openFile}
                onClick={() => openFile?.(path)}
              >
                <PaperClipOutlined />
                <span>{name}</span>
              </button>
            ))}
          </>
        ) : (
          <Markdown
            remarkPlugins={plugins}
            components={{
              a: ({ href, children }) => (
                <a href={href} target="_blank" rel="noopener noreferrer">
                  {children}
                </a>
              ),
              img: ({ alt, src }) => (
                <a href={src} target="_blank" rel="noopener noreferrer">
                  {alt || t("图片")}
                </a>
              ),
            }}
          >
            {text}
          </Markdown>
        )}
        {role === "assistant" && (
          <Typography.Text copyable={{ text, icon: <CopyOutlined /> }} />
        )}
      </div>
    </article>
  );
});

export function Approval({
  decision,
  choose,
}: { decision: Decision; choose: (d: Decision, opt: string) => void }) {
  return (
    <section className="cl-approval">
      <b>{t("允许执行此操作吗？")}</b>
      <p>{decision.toolCall.title}</p>
      {decision.toolCall.rawInput != null && (
        <pre>{JSON.stringify(decision.toolCall.rawInput, null, 2)}</pre>
      )}
      {decision.options.map((o) => (
        <Button
          key={o.optionId}
          type={o.kind === "allow_once" ? "primary" : "default"}
          onClick={() => choose(decision, o.optionId)}
        >
          {o.name}
        </Button>
      ))}
    </section>
  );
}

// Download locally. Attachments, reasoning and raw tool responses can contain
// credentials or bulky binary data; native /export is available separately.
function download(rows: Card[]) {
  const text = rows
    .filter(({ role }) => role === "user" || role === "assistant")
    .map(
      ({ role, text }) =>
        `## ${role === "user" ? t("用户") : "Claurst"}\n\n${text}`,
    )
    .join("\n\n");
  const uri = URL.createObjectURL(
    new Blob([text], { type: "text/markdown;charset=utf-8" }),
  );
  const link = document.createElement("a");
  link.href = uri;
  link.download = `Claurst-${new Date().toISOString().slice(0, 10)}.md`;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(uri), 1000);
}

export function SessionMenu({
  rows,
  canResume,
  choose,
}: {
  rows: Card[];
  canResume: boolean;
  choose: (value: string) => void;
}) {
  const actions = canResume
    ? [
        { key: "/rename", label: t("重命名会话") },
        { key: "/fork", label: t("创建会话分支") },
        { key: "/tag", label: t("管理会话标签") },
        { key: "/export", label: t("在服务器导出") },
      ]
    : [];
  return (
    <Dropdown
      trigger={["click"]}
      placement="topRight"
      menu={{
        items: [
          { key: "download", label: t("下载对话文本（Markdown）") },
          ...actions,
        ],
        onClick: ({ key }) =>
          key === "download" ? download(rows) : choose(key),
      }}
    >
      <button type="button" aria-label={t("会话操作")}>
        <MoreOutlined />
      </button>
    </Dropdown>
  );
}

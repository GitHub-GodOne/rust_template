import { Button, Segmented, Space } from "antd";
import MarkdownIt from "markdown-it";
import { useDeferredValue, useMemo, useRef, useState } from "react";
import { t } from "../../../i18n";
import "./article-editor.css";

const markdown = new MarkdownIt({ html: false, linkify: true });
const formats = [
  [t("标题"), "## ", ""],
  [t("粗体"), "**", "**"],
  [t("列表"), "- ", ""],
  [t("代码块"), "\n```\n", "\n```\n"],
  [t("链接"), "[", "](https://)"],
];

export function MarkdownEditor({
  value = "",
  onChange,
  id,
}: { value?: string; onChange?: (text: string) => void; id?: string }) {
  const area = useRef<HTMLTextAreaElement>(null);
  const [mode, setMode] = useState("split");
  const deferred = useDeferredValue(value);
  const rendered = useMemo(() => markdown.render(deferred), [deferred]);
  function wrap(before: string, after: string) {
    const el = area.current;
    if (!el) return;
    const { selectionStart: start, selectionEnd: end } = el;
    onChange?.(
      value.slice(0, start) +
        before +
        value.slice(start, end) +
        after +
        value.slice(end),
    );
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(start + before.length, end + before.length);
    });
  }
  return (
    <div className="article-markdown">
      <div className="article-editor-tools">
        <Space wrap size={2}>
          {formats.map(([label, before, after]) => (
            <Button
              key={label}
              type="text"
              size="small"
              disabled={mode === "preview"}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => wrap(before, after)}
            >
              {label}
            </Button>
          ))}
        </Space>
        <Segmented
          value={mode}
          onChange={setMode}
          options={[
            { label: t("编辑"), value: "edit" },
            { label: t("对照"), value: "split" },
            { label: t("预览"), value: "preview" },
          ]}
        />
      </div>
      <div className={`article-panes mode-${mode}`}>
        {mode !== "preview" && (
          <textarea
            id={id}
            ref={area}
            aria-label="Markdown"
            spellCheck={false}
            value={value}
            onChange={(e) => onChange?.(e.target.value)}
          />
        )}
        {mode !== "edit" && (
          <div
            className="article-preview"
            aria-label={t("预览")}
            // biome-ignore lint/security/noDangerouslySetInnerHtml: markdown-it escapes raw HTML and validates link protocols.
            dangerouslySetInnerHTML={{ __html: rendered }}
          />
        )}
      </div>
    </div>
  );
}

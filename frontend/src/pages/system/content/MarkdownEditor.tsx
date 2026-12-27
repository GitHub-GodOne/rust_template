import MDEditor, { commands as c, type ICommand } from "@uiw/react-md-editor";
import { Grid } from "antd";
import { useMemo } from "react";
import rehypeSanitize from "rehype-sanitize";
import { t } from "../../../i18n";
import { useThemeStore } from "../../../stores/theme";
import "./article-editor.css";

function tool(command: ICommand, label: string): ICommand {
  return {
    ...command,
    buttonProps: { ...command.buttonProps, title: label, "aria-label": label },
  };
}

export function MarkdownEditor({
  value = "",
  onChange,
  id,
}: { value?: string; onChange?: (text: string) => void; id?: string }) {
  const theme = useThemeStore((s) => s.resolved);
  const wide =
    Grid.useBreakpoint().md ?? window.matchMedia("(min-width: 768px)").matches;
  const toolbar = useMemo(
    () => [
      tool(c.title, t("标题")),
      tool(c.bold, t("粗体")),
      tool(c.italic, t("斜体")),
      tool(c.strikethrough, t("删除线")),
      tool(c.hr, t("分隔线")),
      c.divider,
      tool(c.link, t("链接")),
      tool(c.image, t("图片")),
      tool(c.quote, t("引用")),
      tool(c.code, t("行内代码")),
      tool(c.codeBlock, t("代码块")),
      tool(c.table, t("表格")),
      c.divider,
      tool(c.unorderedListCommand, t("无序列表")),
      tool(c.orderedListCommand, t("有序列表")),
      tool(c.checkedListCommand, t("任务列表")),
    ],
    [],
  );
  const modes = useMemo(
    () => [
      tool(c.codeEdit, t("编辑")),
      tool(c.codeLive, t("对照")),
      tool(c.codePreview, t("预览")),
      tool(c.fullscreen, t("全屏")),
    ],
    [],
  );
  return (
    <div className="article-markdown" data-color-mode={theme}>
      <MDEditor
        key={wide ? "wide" : "small"}
        value={value}
        onChange={(next) => onChange?.(next ?? "")}
        textareaProps={{ id, spellCheck: false, "aria-label": t("正文") }}
        preview={wide ? "live" : "edit"}
        height={wide ? 520 : 400}
        minHeight={260}
        commands={toolbar}
        extraCommands={modes}
        previewOptions={{ skipHtml: true, rehypePlugins: [rehypeSanitize] }}
      />
    </div>
  );
}

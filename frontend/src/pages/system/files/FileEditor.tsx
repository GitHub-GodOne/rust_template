import {
  AlignLeftOutlined,
  CodeOutlined,
  ColumnHeightOutlined,
  FileMarkdownOutlined,
  FullscreenExitOutlined,
  FullscreenOutlined,
  LineHeightOutlined,
  RedoOutlined,
  SaveOutlined,
  SearchOutlined,
  UndoOutlined,
} from "@ant-design/icons";
import { indentWithTab, redo, undo } from "@codemirror/commands";
import { jsonParseLinter } from "@codemirror/lang-json";
import { LanguageDescription, foldAll, unfoldAll } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { linter } from "@codemirror/lint";
import { gotoLine, openSearchPanel } from "@codemirror/search";
import { Compartment, EditorState } from "@codemirror/state";
import { oneDark } from "@codemirror/theme-one-dark";
import { EditorView, keymap } from "@codemirror/view";
import { Button, Select, Spin, Tooltip, message } from "antd";
import { basicSetup } from "codemirror";
import {
  type ReactNode,
  Suspense,
  lazy,
  useEffect,
  useRef,
  useState,
} from "react";
import { t } from "../../../i18n";
import { useThemeStore } from "../../../stores/theme";
import { reportError } from "../../../utils/diagnostics";
import "./file-editor.css";

const Markdown = lazy(() =>
  import("../content/MarkdownEditor").then((m) => ({
    default: m.MarkdownEditor,
  })),
);
const choices = languages.map((l) => ({ label: l.name, value: l.name }));
type Props = {
  filename: string;
  value: string;
  onChange: (text: string) => void;
  onSave: () => void;
};

export default function FileEditor({
  filename,
  value,
  onChange,
  onSave,
}: Props) {
  const markdown = /\.(md|markdown)$/i.test(filename);
  const [source, setSource] = useState(!markdown);
  const [language, setLanguage] = useState(
    () => LanguageDescription.matchFilename(languages, filename)?.name ?? "",
  );
  const [wrap, setWrap] = useState(!language || markdown);
  const [full, setFull] = useState(false);
  const [position, setPosition] = useState([1, 1]);
  const theme = useThemeStore((s) => s.resolved);
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView>();
  const current = useRef({ value, onChange });
  current.current = { value, onChange };
  const [config] = useState(() => ({
    language: new Compartment(),
    theme: new Compartment(),
    wrap: new Compartment(),
  }));
  useEffect(() => {
    if (!source || !host.current) return;
    const initial = current.current.value;
    const ending = initial.includes("\r\n") ? "\r\n" : "\n";
    const editor = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: initial.replaceAll("\r\n", "\n"),
        extensions: [
          basicSetup,
          keymap.of([indentWithTab]),
          config.language.of([]),
          config.theme.of([]),
          config.wrap.of([]),
          EditorView.contentAttributes.of({
            "aria-label": t("文件内容编辑器"),
            spellcheck: "false",
          }),
          EditorView.updateListener.of((u) => {
            if (u.docChanged)
              current.current.onChange(
                u.state.doc.sliceString(0, undefined, ending),
              );
            if (u.docChanged || u.selectionSet) {
              const head = u.state.selection.main.head;
              const line = u.state.doc.lineAt(head);
              setPosition([line.number, head - line.from + 1]);
            }
          }),
        ],
      }),
    });
    view.current = editor;
    return () => {
      editor.destroy();
      view.current = undefined;
    };
  }, [source, config]);
  useEffect(() => {
    const editor = view.current;
    if (!source || !editor) return;
    editor.dispatch({
      effects: [
        config.wrap.reconfigure(wrap ? EditorView.lineWrapping : []),
        config.theme.reconfigure(theme === "dark" ? oneDark : []),
      ],
    });
  }, [config, wrap, theme, source]);
  useEffect(() => {
    const editor = view.current;
    if (!editor || !source) return;
    let active = true;
    const lang = languages.find((l) => l.name === language);
    editor.dispatch({ effects: config.language.reconfigure([]) });
    if (lang)
      void lang
        .load()
        .then((ext) => {
          if (active)
            editor.dispatch({
              effects: config.language.reconfigure([
                ext,
                ...(language === "JSON" ? [linter(jsonParseLinter())] : []),
              ]),
            });
        })
        .catch((error) => {
          if (active) reportError(t("加载语言支持失败"), error);
        });
    return () => {
      active = false;
    };
  }, [config, language, source]);
  const action = (
    label: string,
    icon: ReactNode,
    run: () => void,
    selected = false,
  ) => (
    <Tooltip title={label}>
      <Button
        type="text"
        size="small"
        aria-label={label}
        aria-pressed={selected}
        icon={icon}
        onClick={run}
      />
    </Tooltip>
  );
  const command = (fn: (v: EditorView) => unknown) => () => {
    if (view.current) {
      view.current.focus();
      fn(view.current);
    }
  };
  return (
    <section
      className={`file-code-editor${full ? " expanded" : ""}`}
      onKeyDownCapture={(e) => {
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
          e.preventDefault();
          e.stopPropagation();
          onSave();
        }
        if (
          full &&
          e.key === "Escape" &&
          !view.current?.dom.querySelector(".cm-search")
        ) {
          e.stopPropagation();
          setFull(false);
        }
      }}
    >
      <div className="file-code-tools">
        {markdown &&
          action(
            source ? t("Markdown 预览") : t("源代码"),
            source ? <FileMarkdownOutlined /> : <CodeOutlined />,
            () => setSource(!source),
          )}
        {source && (
          <>
            <Select
              showSearch
              size="small"
              aria-label={t("语言模式")}
              value={language}
              onChange={setLanguage}
              optionFilterProp="label"
              popupMatchSelectWidth={190}
              options={[{ label: t("纯文本"), value: "" }, ...choices]}
            />
            {action(t("撤销"), <UndoOutlined />, command(undo))}
            {action(t("重做"), <RedoOutlined />, command(redo))}
            {action(
              t("查找与替换"),
              <SearchOutlined />,
              command(openSearchPanel),
            )}
            {action(
              t("自动换行"),
              <AlignLeftOutlined />,
              () => setWrap(!wrap),
              wrap,
            )}
            {action(t("折叠全部"), <ColumnHeightOutlined />, command(foldAll))}
            {action(t("展开全部"), <LineHeightOutlined />, command(unfoldAll))}
            {language === "JSON" && (
              <Button
                type="text"
                size="small"
                onClick={command((editor) => {
                  try {
                    const doc = editor.state.doc;
                    editor.dispatch({
                      changes: {
                        from: 0,
                        to: doc.length,
                        insert: JSON.stringify(
                          JSON.parse(doc.toString()),
                          null,
                          2,
                        ),
                      },
                    });
                  } catch {
                    message.warning(t("请先修正 JSON 格式"));
                  }
                })}
              >
                JSON
              </Button>
            )}
            <Button
              type="text"
              size="small"
              title={t("跳转到行")}
              onClick={command(gotoLine)}
            >
              {position.join(":")}
            </Button>
          </>
        )}
        <span style={{ flex: 1 }} />
        {action(
          full ? t("退出全屏") : t("全屏"),
          full ? <FullscreenExitOutlined /> : <FullscreenOutlined />,
          () => setFull(!full),
        )}
        {action(t("保存"), <SaveOutlined />, onSave)}
      </div>
      {source ? (
        <div ref={host} className="file-code-host" />
      ) : (
        <Suspense fallback={<Spin />}>
          <Markdown value={value} onChange={onChange} />
        </Suspense>
      )}
    </section>
  );
}

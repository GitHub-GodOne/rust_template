import {
  AppstoreOutlined,
  ArrowUpOutlined,
  CloseOutlined,
  CodeOutlined,
  ControlOutlined,
  CopyOutlined,
  DownOutlined,
  FolderOpenOutlined,
  HistoryOutlined,
  MenuFoldOutlined,
  MenuUnfoldOutlined,
  PaperClipOutlined,
  PlusOutlined,
  ReloadOutlined,
  SearchOutlined,
  SettingOutlined,
  StopOutlined,
  ThunderboltOutlined,
} from "@ant-design/icons";
import { useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Dropdown,
  Input,
  Modal,
  Result,
  Spin,
  Tooltip,
  Typography,
} from "antd";
import type { TextAreaRef } from "antd/es/input/TextArea";
import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  type BackgroundRun,
  type Workspace,
  history,
  selectWorkspace,
} from "../../../api/admin/claurst";
import { savePreference } from "../../../api/preferences";
import { usePaneDivider } from "../../../components/usePaneDivider";
import { t } from "../../../i18n";
import { WorkspaceHome } from "../../../layouts/WorkspaceHome";
import { useWorkspaceViewport } from "../../../layouts/useWorkspaceViewport";
import { useAuthStore } from "../../../stores/auth";
import { reportError } from "../../../utils/diagnostics";
import {
  ChatAttachments,
  canAttach,
  prepareAttachments,
} from "./ChatAttachments";
import { CommandPalette, Mark } from "./Controls";
import { FollowUps } from "./FollowUps";
import { ModelPicker, modelSource } from "./ModelPicker";
import { QuestionCard } from "./QuestionCard";
import { TerminalPane } from "./TerminalPane";
import { Approval, Message, SessionMenu } from "./Transcript";
import { WorkspaceDrawer } from "./WorkspaceDrawer";
import catalog from "./catalog.json";
import { type DisplayMode, attachmentPrompt } from "./protocol";
import { useEngine } from "./useEngine";
import { type ModelChoice, useWorkbenchSettings } from "./useWorkbenchSettings";
import "./claurst.css";

const modes = () =>
  [
    ["chat", t("对话")],
    ["live", t("实时协作")],
    ["terminal", t("交互终端")],
    ["pipe", t("命令行")],
  ] as const;
function Tools({ action }: { action: (s: string) => void }) {
  return (
    <div className="cl-shortcuts">
      {[
        ["/connect", t("连接模型")],
        ["/mcp", "MCP"],
        ["/agents", t("智能体")],
        ["/skills", t("技能")],
        ["/help", t("全部命令")],
      ].map(([key, label]) => (
        <button type="button" key={key} onClick={() => action(key)}>
          {label}
        </button>
      ))}
    </div>
  );
}

export default function ClaurstPage({ visible }: { visible: boolean }) {
  const pid = useAuthStore((s) => s.user?.pid);
  const admin = useAuthStore((s) =>
    s.roles.some((r) => r.code === "super_admin"),
  );
  if (!admin || !pid)
    return <Result status="403" title={t("仅超级管理员可使用 Claurst")} />;
  return <Workbench key={pid} pid={pid} visible={visible} />;
}

function Workbench({ pid, visible }: { pid: string; visible: boolean }) {
  const navigate = useNavigate();
  const openSettings = () => navigate("/admin/system/settings?tab=claurst");
  const [palette, setPalette] = useState<string>();
  const [mobileRail, setRail] = useState(false);
  const [saving, setSaving] = useState(false);
  const cache = useQueryClient();
  const [filter, setFilter] = useState("");
  const composer = useRef<TextAreaRef>(null);
  const [prompt, setPrompt] = useState("");
  const [suggestion, setSuggestion] = useState(0);
  const [files, setFiles] = useState<File[]>([]);
  const [uploading, setUploading] = useState(false);
  const [browsing, setBrowsing] = useState<string>();
  const [runDirectory, setRunDirectory] = useState<string>();
  const [raw, setRaw] = useState("--help");
  const [stdin, setStdin] = useState("");
  const [eof, setEof] = useState(true);
  const [loading, setLoading] = useState(false);
  const area = useWorkspaceViewport(visible);
  const pane = usePaneDivider(area, pid, "claurst");
  const rail = pane.compact ? mobileRail : !pane.collapsed;
  const list = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  const file = useRef<HTMLInputElement>(null);
  const {
    query: workspaceQuery,
    options,
    model,
  } = useWorkbenchSettings(pid, visible);
  const directories = workspaceQuery.data?.directories ?? [];
  const directory = runDirectory ?? workspaceQuery.data?.cwd ?? "";
  const folder = directories.find((d) => d.path === directory);
  const selectDirectory = async (cwd: string) => {
    if (cwd === directory && !runDirectory) return;
    await selectWorkspace(cwd);
    setRunDirectory(undefined);
    cache.setQueryData<Workspace>(["claurst", pid, "sessions"], (data) =>
      data ? { ...data, cwd } : data,
    );
  };
  const connection = workspaceQuery.data?.workbench;
  const meter = workspaceQuery.data?.usage;
  const choice =
    model.data?.connection === modelSource(connection) ? model.data : null;
  const opts = {
    cwd: directory,
    extras: options.data ?? {},
    ...workspaceQuery.data?.defaults,
    model: choice?.model || connection?.model,
    provider: connection ? undefined : choice?.provider || undefined,
  };
  const ready = !!workspaceQuery.data && !options.isPending && !model.isPending;
  const engine = useEngine(
    () => void workspaceQuery.refetch(),
    (usage) =>
      cache.setQueryData<Workspace>(["claurst", pid, "sessions"], (data) =>
        data ? { ...data, usage } : data,
      ),
  );
  const { mode, rows, busy, active, usage } = engine;
  const runs = workspaceQuery.data?.runs;
  const waiting = !!(engine.questions.length || engine.requests.length);
  const refreshWorkspace = workspaceQuery.refetch;
  useEffect(() => {
    if (active && engine.reference && (mode === "chat" || mode === "live")) {
      void refreshWorkspace({ cancelRefetch: waiting });
    }
  }, [active, engine.reference, mode, refreshWorkspace, waiting]);
  const sessions = (workspaceQuery.data?.sessions ?? [])
    .filter((s) => !runs?.some((r) => r.session === s.id))
    .filter((s) =>
      [s.title, s.model, s.id, s.working_dir, ...s.tags]
        .join(" ")
        .toLowerCase()
        .includes(filter.toLowerCase()),
    );
  const needle = prompt.slice(1).toLowerCase();
  const slash =
    prompt.startsWith("/") && !/\s/.test(prompt)
      ? catalog.commands
          .filter(
            (c) =>
              c.name.includes(needle) ||
              c.aliases.some((alias) => alias.startsWith(needle)),
          )
          .sort(
            (a, b) =>
              Number(b.name.startsWith(needle)) -
              Number(a.name.startsWith(needle)),
          )
          .slice(0, 5)
      : [];
  const picked = slash[suggestion] ?? slash[0];
  const closeRail = () => {
    if (window.innerWidth <= 1050) setRail(false);
  };
  useEffect(() => {
    if (!visible || palette !== undefined || mode === "terminal") return;
    const open = (event: KeyboardEvent) => {
      if (
        event.key !== "/" ||
        event.ctrlKey ||
        event.metaKey ||
        event.altKey ||
        event.isComposing
      )
        return;
      if (
        event.target instanceof Element &&
        event.target.closest(
          'input, textarea, [contenteditable], [role="dialog"]',
        )
      )
        return;
      event.preventDefault();
      setPalette("");
    };
    window.addEventListener("keydown", open);
    return () => window.removeEventListener("keydown", open);
  }, [visible, palette, mode]);
  const last = rows.at(-1);
  useEffect(() => {
    if ((last || waiting || busy) && pinned.current && list.current)
      list.current.scrollTop = list.current.scrollHeight;
  }, [last, waiting, busy]);
  useEffect(() => {
    const before = (event: BeforeUnloadEvent) => {
      if (active && (mode === "pipe" || mode === "terminal")) {
        event.preventDefault();
        event.returnValue = true;
      }
    };
    window.addEventListener("beforeunload", before);
    return () => window.removeEventListener("beforeunload", before);
  }, [active, mode]);

  function replace(action: () => void) {
    if (uploading) return;
    if (!active || mode === "chat" || mode === "live") {
      action();
      return;
    }
    Modal.confirm({
      title: t("停止当前运行并切换？"),
      onOk: action,
      okText: t("切换"),
      cancelText: t("取消"),
    });
  }
  function change(next: DisplayMode) {
    if (mode === next && next !== "chat") return;
    replace(() => {
      if (runDirectory && folder)
        void selectDirectory(runDirectory).catch((error) =>
          reportError(t("切换工作目录失败"), error),
        );
      engine.clear(next);
      setPrompt("");
      setFiles([]);
      closeRail();
      pinned.current = true;
      if (next === "terminal") engine.openConsole(opts);
    });
  }
  function restore(id: string) {
    replace(async () => {
      setLoading(true);
      try {
        const previous = await history(id);
        if (
          previous.working_dir &&
          directories.some((d) => d.path === previous.working_dir)
        ) {
          await selectDirectory(previous.working_dir);
        }
        pinned.current = true;
        setRunDirectory(
          directories.find((d) => d.path === previous.working_dir)?.path,
        );
        engine.clear("chat", previous);
        setPrompt("");
        setFiles([]);
        closeRail();
      } catch (err) {
        engine.setError(String(err));
      } finally {
        setLoading(false);
      }
    });
  }
  function choose(value: string, cli = false) {
    setPalette(undefined);
    closeRail();
    if (cli) {
      replace(() => {
        engine.clear("pipe");
        setRaw(value);
        setStdin("");
        setEof(value !== "acp");
      });
    } else if (mode === "terminal" && active) {
      engine.terminal.current?.stage(value);
    } else replace(() => engine.openConsole(opts, undefined, value));
  }
  async function submit() {
    if (
      !ready ||
      saving ||
      busy ||
      uploading ||
      (!prompt.trim() && !files.length)
    )
      return;
    if (!files.length && (prompt.startsWith("/") || prompt.startsWith("!"))) {
      choose(prompt);
      setPrompt("");
      return;
    }
    pinned.current = true;
    try {
      if (files.length && !folder?.root_key)
        throw new Error(t("请先选择工作目录"));
      setUploading(true);
      const { images, paths } = await prepareAttachments(
        files,
        folder?.root_key ?? "",
      );
      if (paths.length)
        void cache.invalidateQueries({
          queryKey: ["admin-file-browser", folder?.root_key],
        });
      const request = attachmentPrompt(prompt, paths);
      engine.send(request, opts, images);
      setPrompt("");
      setFiles([]);
    } catch (error) {
      reportError(t("发送附件失败"), error);
    } finally {
      setUploading(false);
    }
  }
  function attach(list: FileList | File[]) {
    if (uploading) return;
    const next = [...files, ...Array.from(list)];
    try {
      canAttach(next);
      setFiles(next);
    } catch (error) {
      reportError(t("无法添加附件"), error);
    }
  }

  async function switchModel(next: ModelChoice) {
    setSaving(true);
    try {
      const result = await savePreference("claurst_model", next);
      cache.setQueryData(["claurst", pid, "model"], result.value);
      if (mode === "live" && active) engine.clear("live");
    } catch (error) {
      reportError(t("保存失败"), error);
    } finally {
      setSaving(false);
    }
  }
  const initialized = useRef(false);
  const resumeKey = `claurst:active:${pid}`;
  const resume = (item: BackgroundRun) => {
    if (item.id === engine.reference && active) return;
    replace(() => {
      pinned.current = true;
      setPrompt("");
      setFiles([]);
      closeRail();
      setRunDirectory(item.cwd);
      engine.resume(item);
    });
  };
  useEffect(() => {
    if (
      !visible ||
      !workspaceQuery.isFetchedAfterMount ||
      !runs ||
      initialized.current
    )
      return;
    const timer = window.setTimeout(() => {
      initialized.current = true;
      if (active || rows.length) return;
      let last = "";
      try {
        last = sessionStorage.getItem(resumeKey) ?? "";
      } catch {}
      const item =
        runs.find((r) => r.id === last) ??
        runs.find((r) => !r.connected && !r.done) ??
        runs.find((r) => !r.connected);
      if (item) {
        setRunDirectory(item.cwd);
        engine.resume(item);
      }
    }, 0);
    return () => window.clearTimeout(timer);
  }, [
    visible,
    workspaceQuery.isFetchedAfterMount,
    runs,
    active,
    rows.length,
    resumeKey,
    engine.resume,
  ]);
  useEffect(() => {
    if (active && engine.reference && (mode === "chat" || mode === "live")) {
      try {
        sessionStorage.setItem(resumeKey, engine.reference);
      } catch {}
    }
  }, [active, engine.reference, mode, resumeKey]);
  const terminal = mode === "terminal";
  const pipe = mode === "pipe";
  const welcome = rows.length === 0;
  const question = engine.questions[0];
  const [reply, setReply] = useState<{ id: string; value: string }>();
  const replyText = reply?.id === question?.id ? (reply?.value ?? "") : "";
  function answerQuestion(value: string) {
    if (!question) return;
    pinned.current = true;
    engine.answer(question.id, value);
    setReply(undefined);
  }
  return (
    <div className={`cl-app ${rail ? "cl-rail-visible" : ""}`} ref={area}>
      {browsing !== undefined && folder && (
        <WorkspaceDrawer
          folder={folder}
          file={browsing}
          close={() => setBrowsing(undefined)}
        />
      )}
      {rail && pane.compact && (
        <button
          type="button"
          className="cl-backdrop"
          aria-label={t("收起")}
          onClick={() => setRail(false)}
        />
      )}
      <aside id="claurst-history" className="cl-rail">
        <div className="cl-brand">
          <Mark small />
          Claurst <small>v{catalog.version}</small>
        </div>
        <button type="button" className="cl-new" onClick={() => change("chat")}>
          <PlusOutlined />
          {t("新建对话")}
        </button>
        <button type="button" onClick={() => setPalette("")}>
          <AppstoreOutlined />
          {t("命令面板")}
          <kbd>/</kbd>
        </button>
        <div className="cl-filter">
          <SearchOutlined />
          <input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder={t("搜索历史会话")}
          />
        </div>
        <div className="cl-label">
          <HistoryOutlined />
          {t("最近会话")}
          <button
            type="button"
            aria-label={t("刷新")}
            onClick={() => void workspaceQuery.refetch()}
          >
            <ReloadOutlined spin={workspaceQuery.isFetching} />
          </button>
        </div>
        <div className="cl-history">
          {runs
            ?.filter((item) =>
              item.title.toLowerCase().includes(filter.toLowerCase()),
            )
            .map((item) => (
              <button
                key={item.id}
                type="button"
                className={engine.reference === item.id ? "selected" : ""}
                onClick={() => resume(item)}
              >
                <span>{item.title?.split("\n")[0] || t("对话")}</span>
                <small>
                  {item.done
                    ? t("已完成")
                    : item.waiting
                      ? t("待回答")
                      : t("运行中")}
                </small>
              </button>
            ))}
          {sessions.map((item) => (
            <button
              type="button"
              key={item.id}
              title={item.working_dir || item.id}
              className={item.id === engine.session ? "selected" : ""}
              onClick={() => restore(item.id)}
            >
              <span>{item.title || item.id}</span>
              <small>
                {new Date(item.updated_at).toLocaleDateString(undefined, {
                  month: "short",
                  day: "numeric",
                })}
              </small>
            </button>
          ))}
          {!sessions.length && !runs?.length && !workspaceQuery.isFetching && (
            <p>{t("暂无会话")}</p>
          )}
        </div>
        {meter && (
          <small className="cl-usage">
            {t("今日任务")} · {meter.used} / {meter.limit ?? "∞"}
          </small>
        )}
        <button type="button" onClick={openSettings}>
          <SettingOutlined />
          {t("系统设置")}
        </button>
      </aside>
      {pane.divider}
      <main className="cl-main">
        <header className="cl-bar">
          <WorkspaceHome mobileOnly />
          <button
            type="button"
            onClick={() => (pane.compact ? setRail(!rail) : pane.toggle())}
            aria-label={t("切换会话列表")}
          >
            {rail ? <MenuFoldOutlined /> : <MenuUnfoldOutlined />}
          </button>
          <Dropdown
            trigger={["click"]}
            placement="bottom"
            menu={{
              selectable: true,
              selectedKeys: [mode],
              items: modes().map(([id, label]) => ({
                key: id,
                label,
                onClick: () => {
                  if (id !== mode) change(id);
                },
              })),
            }}
          >
            <button type="button" className="cl-mode-picker">
              {modes().find(([id]) => id === mode)?.[1]} <DownOutlined />
            </button>
          </Dropdown>
          <nav>
            {modes().map(([id, label]) => (
              <button
                type="button"
                key={id}
                className={id === mode ? "selected" : ""}
                onClick={() => {
                  if (id !== mode) change(id);
                }}
              >
                {label}
              </button>
            ))}
          </nav>
          <button
            type="button"
            className="cl-folder-open"
            title={t("打开工作目录")}
            aria-label={t("打开工作目录")}
            disabled={!folder?.root_key}
            onClick={() => setBrowsing("")}
          >
            <FolderOpenOutlined />
          </button>
          <Dropdown
            trigger={["click"]}
            placement="bottomRight"
            menu={{
              selectable: true,
              selectedKeys: [directory],
              items: directories.map((d) => ({
                key: d.path,
                label: d.name,
                title: d.path,
                onClick: () => {
                  if (d.path !== directory)
                    replace(async () => {
                      try {
                        await selectDirectory(d.path);
                        setFiles([]);
                        engine.clear("chat");
                      } catch (error) {
                        reportError(t("切换工作目录失败"), error);
                      }
                    });
                },
              })),
            }}
          >
            <button
              type="button"
              className="cl-folder"
              aria-label={t("服务器工作目录")}
              title={directory}
            >
              <DownOutlined />
              <span>
                {directories.find((d) => d.path === directory)?.name ||
                  t("服务器工作目录")}
              </span>
            </button>
          </Dropdown>
          <button
            type="button"
            aria-label={t("命令面板")}
            onClick={() => setPalette("")}
          >
            <CodeOutlined />
          </button>
          <button
            type="button"
            aria-label={t("系统设置")}
            onClick={openSettings}
          >
            <ControlOutlined />
          </button>
        </header>
        {(workspaceQuery.isError || options.isError || model.isError) && (
          <Alert
            type="error"
            message={t("加载工作台设置失败")}
            action={
              <Button
                onClick={() =>
                  void cache.invalidateQueries({ queryKey: ["claurst", pid] })
                }
              >
                {t("重新加载")}
              </Button>
            }
          />
        )}
        {engine.error && (
          <Alert
            type="error"
            showIcon
            message={engine.error}
            description={engine.reference}
            closable
            onClose={() => engine.setError("")}
          />
        )}
        {loading && (
          <div className="cl-loading">
            <Spin />
          </div>
        )}
        {terminal || pipe ? (
          <section className="cl-runner">
            <div className="cl-runbar">
              <code>claurst</code>
              {terminal ? (
                <span>{t("交互终端")}</span>
              ) : (
                <input
                  aria-label={t("命令参数")}
                  spellCheck={false}
                  value={raw}
                  onChange={(e) => setRaw(e.target.value)}
                  placeholder="--help"
                />
              )}
              {!active && engine.code !== undefined && (
                <small>exit {engine.code}</small>
              )}
              {active ? (
                <Button danger onClick={engine.stop}>
                  {t("停止")}
                </Button>
              ) : (
                <>
                  {pipe && (
                    <Button onClick={() => engine.openConsole(opts, raw)}>
                      {t("在终端运行")}
                    </Button>
                  )}
                  <Button
                    type="primary"
                    onClick={() =>
                      terminal
                        ? engine.openConsole(opts)
                        : engine.pipe(opts, raw, stdin, eof)
                    }
                  >
                    {terminal ? t("重新连接") : t("运行")}
                  </Button>
                </>
              )}
            </div>
            {terminal ? (
              <TerminalPane
                ref={engine.terminal}
                active={active}
                send={engine.text}
                control={engine.action}
              />
            ) : (
              <>
                <div className="cl-cli">
                  {catalog.cli.map((item) => (
                    <button
                      type="button"
                      title={item.usage}
                      key={item.name}
                      disabled={active}
                      onClick={() => {
                        setRaw(item.name);
                        setEof(item.name !== "acp");
                        setStdin("");
                      }}
                    >
                      {item.name}
                    </button>
                  ))}
                </div>
                <pre className="cl-stdout">
                  {engine.consoleOut ||
                    (!active
                      ? catalog.cli.find((c) => c.name === raw)?.usage
                      : "")}
                </pre>
                <div className="cl-pipe">
                  <Input.TextArea
                    value={stdin}
                    onChange={(e) => setStdin(e.target.value)}
                    placeholder="stdin"
                    autoSize={{ minRows: 2, maxRows: 6 }}
                  />
                  {active ? (
                    <>
                      <Button
                        onClick={() => {
                          engine.text(`${stdin}\n`);
                          setStdin("");
                        }}
                      >
                        {t("发送")}
                      </Button>
                      <Button onClick={() => engine.action({ type: "eof" })}>
                        EOF
                      </Button>
                    </>
                  ) : (
                    <label>
                      <input
                        type="checkbox"
                        checked={eof}
                        onChange={(e) => setEof(e.target.checked)}
                      />
                      EOF
                    </label>
                  )}
                </div>
              </>
            )}
          </section>
        ) : (
          <section className={`cl-conversation ${welcome ? "welcome" : ""}`}>
            {welcome ? (
              <div className="cl-welcome">
                <h1>
                  <Mark />
                  {mode === "live" ? t("一起解决问题") : t("今天想写点什么？")}
                </h1>
                {mode === "live" && (
                  <p>
                    {t(
                      "实时协作使用 Claurst 账号配置，支持工具审批，仅在本次连接中保留上下文。",
                    )}
                  </p>
                )}
              </div>
            ) : (
              <div
                ref={list}
                className="cl-scroll"
                onScroll={(e) => {
                  const el = e.currentTarget;
                  pinned.current =
                    el.scrollHeight - el.scrollTop - el.clientHeight < 90;
                }}
              >
                <div className="cl-flow">
                  {rows.map((item, i) => (
                    <Message
                      item={item}
                      openFile={folder ? setBrowsing : undefined}
                      key={`${i}-${item.role}`}
                    />
                  ))}
                  {question ? (
                    <QuestionCard
                      key={question.id}
                      item={question}
                      answer={answerQuestion}
                    />
                  ) : (
                    !busy &&
                    !engine.requests.length &&
                    last?.role === "assistant" && (
                      <FollowUps
                        reply={last.text}
                        onChoose={(value) => {
                          setPrompt((previous) =>
                            previous.trim() ? `${previous}\n${value}` : value,
                          );
                          composer.current?.focus({ cursor: "end" });
                        }}
                      />
                    )
                  )}
                  {busy && !question && !engine.requests.length && (
                    <div className="cl-wait">
                      <Mark small />
                      {t("处理中")}
                    </div>
                  )}
                </div>
              </div>
            )}
            <div className="cl-bottom">
              {engine.requests.map((d) => (
                <Approval key={d.id} decision={d} choose={engine.decide} />
              ))}
              <div
                className="cl-compose"
                onDragOver={(e) => {
                  if (e.dataTransfer.types.includes("Files"))
                    e.preventDefault();
                }}
                onDrop={(e) => {
                  if (e.dataTransfer.files.length) {
                    e.preventDefault();
                    if (!question) attach(e.dataTransfer.files);
                  }
                }}
                data-reply={question ? "true" : undefined}
              >
                {!question && slash.length > 0 && (
                  <div className="cl-suggestions">
                    {slash.map((item) => (
                      <button
                        type="button"
                        key={item.name}
                        className={item === picked ? "selected" : ""}
                        onClick={() => {
                          setPrompt("");
                          choose(`/${item.name}`);
                        }}
                      >
                        <b>/{item.name}</b>
                        <span>{item.help || item.group}</span>
                      </button>
                    ))}
                  </div>
                )}
                {!question && !!files.length && (
                  <ChatAttachments
                    files={files}
                    disabled={uploading}
                    onChange={setFiles}
                  />
                )}
                <Input.TextArea
                  ref={composer}
                  disabled={uploading}
                  autoSize={{ minRows: 2, maxRows: 9 }}
                  variant="borderless"
                  value={question ? replyText : prompt}
                  maxLength={question ? 12000 : undefined}
                  placeholder={
                    question
                      ? t("输入回答…")
                      : welcome
                        ? t("输入问题，或键入 / 选择命令")
                        : t("继续对话…")
                  }
                  onPaste={(e) => {
                    if (!question && e.clipboardData.files.length) {
                      e.preventDefault();
                      attach(e.clipboardData.files);
                    }
                  }}
                  onChange={(e) => {
                    if (question) {
                      setReply({ id: question.id, value: e.target.value });
                      return;
                    }
                    setPrompt(e.target.value);
                    setSuggestion(0);
                  }}
                  onKeyDown={(e) => {
                    if (e.nativeEvent.isComposing) return;
                    if (question) {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        if (replyText.trim()) answerQuestion(replyText.trim());
                      }
                      return;
                    }
                    if (picked && !e.shiftKey) {
                      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                        e.preventDefault();
                        setSuggestion(
                          (suggestion +
                            (e.key === "ArrowDown" ? 1 : -1) +
                            slash.length) %
                            slash.length,
                        );
                        return;
                      }
                      if (e.key === "Tab") {
                        e.preventDefault();
                        setPrompt(`/${picked.name} `);
                        return;
                      }
                      if (
                        e.key === "Enter" &&
                        !busy &&
                        (suggestion ||
                          !needle ||
                          picked.name.startsWith(needle))
                      ) {
                        e.preventDefault();
                        setPrompt("");
                        choose(`/${picked.name}`);
                        return;
                      }
                    }
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      submit();
                    }
                  }}
                />
                <footer>
                  {question ? (
                    <Button type="text" onClick={engine.cancel}>
                      {t("停止")}
                    </Button>
                  ) : (
                    <>
                      <Tooltip title={t("命令面板")}>
                        <button type="button" onClick={() => setPalette("")}>
                          <PlusOutlined />
                        </button>
                      </Tooltip>
                      <button
                        type="button"
                        aria-label={t("添加附件")}
                        title={t("添加附件")}
                        onClick={() => file.current?.click()}
                        disabled={uploading}
                      >
                        <PaperClipOutlined />
                      </button>
                      <input
                        type="file"
                        multiple
                        hidden
                        ref={file}
                        onChange={(e) => {
                          if (e.target.files) attach(e.target.files);
                          e.target.value = "";
                        }}
                      />
                      {mode !== "live" && (
                        <button type="button" onClick={openSettings}>
                          <ThunderboltOutlined />
                          {opts.permission === "bypass-permissions"
                            ? t("免确认")
                            : opts.permission === "accept-edits"
                              ? t("接受编辑")
                              : opts.permission === "plan"
                                ? t("计划模式")
                                : t("默认权限")}
                        </button>
                      )}
                      <ModelPicker
                        pid={pid}
                        connection={connection}
                        choice={choice}
                        busy={busy || saving || !ready}
                        onChange={(next) => {
                          if (mode === "live" && active)
                            replace(() => void switchModel(next));
                          else void switchModel(next);
                        }}
                      />
                    </>
                  )}
                  <button
                    className="cl-submit"
                    aria-label={
                      question ? t("提交回答") : busy ? t("停止") : t("发送")
                    }
                    type="button"
                    disabled={
                      question
                        ? !replyText.trim()
                        : !busy &&
                          (!ready ||
                            saving ||
                            uploading ||
                            (!prompt.trim() && !files.length))
                    }
                    onClick={
                      question
                        ? () => answerQuestion(replyText.trim())
                        : busy
                          ? engine.cancel
                          : submit
                    }
                  >
                    {uploading ? (
                      <Spin size="small" />
                    ) : busy && !question ? (
                      <StopOutlined />
                    ) : (
                      <ArrowUpOutlined />
                    )}
                  </button>
                </footer>
              </div>
              {welcome ? (
                <Tools
                  action={(key) =>
                    key === "/help" ? setPalette("") : choose(key)
                  }
                />
              ) : (
                <div className="cl-meta">
                  <span>{engine.title.split("\n")[0]}</span>
                  <SessionMenu
                    rows={rows}
                    canResume={mode === "chat" && !!engine.session && !busy}
                    choose={choose}
                  />
                  {usage.cost != null && (
                    <small>
                      {usage.input ?? 0} ↑ {usage.output ?? 0} ↓ · ${" "}
                      {usage.cost.toFixed(5)}
                    </small>
                  )}
                  {engine.reference && (
                    <Typography.Text
                      copyable={{
                        text: engine.reference,
                        icon: <CopyOutlined />,
                      }}
                      title={engine.reference}
                    />
                  )}
                </div>
              )}
            </div>
          </section>
        )}
        {engine.diagnostic && (
          <details className="cl-log" open={!!engine.error}>
            <summary>stderr · {engine.reference}</summary>
            <pre>{engine.diagnostic}</pre>
          </details>
        )}
      </main>
      {visible && palette !== undefined && (
        <CommandPalette
          initial={palette}
          close={() => setPalette(undefined)}
          choose={choose}
        />
      )}
    </div>
  );
}

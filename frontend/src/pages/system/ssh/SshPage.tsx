import { WorkspaceHome } from "../../../layouts/WorkspaceHome";
import { RemoteFullscreenButton, useRemoteFullscreen } from "../remote-desktop/RemoteFullscreen";
import {
  AppstoreOutlined,
  ClearOutlined,
  CloseOutlined,
  CodeOutlined,
  CopyOutlined,
  DisconnectOutlined,
  EditOutlined,
  ExclamationCircleOutlined,
  FolderOpenOutlined,
  FullscreenOutlined,
  LinkOutlined,
  LoadingOutlined,
  MoreOutlined,
  PlusOutlined,
  PoweroffOutlined,
  ReloadOutlined,
  SendOutlined,
  SnippetsOutlined,
  ThunderboltOutlined,
} from "@ant-design/icons";
import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import type { IDisposable } from "@xterm/xterm";
import { reportError, showValidationHint } from "../../../utils/diagnostics";
import "@xterm/xterm/css/xterm.css";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Button,
  Card,
  Drawer,
  Empty,
  Input,
  Modal,
  Popconfirm,
  Select,
  Space,
  Spin,
  Tooltip,
  Typography,
  message,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  type SshFileRecord,
  buildSshSessionWebSocketUrl,
  closeSshSession,
  createSshSession,
  createSshSessionTicket,
  fetchSshSessionFiles,
  fetchSshSessions,
  fetchSshTargets,
  previewSshSessionFile,
  renameSshSession,
} from "../../../api/admin/ssh";
import { fetchPreference, savePreference } from "../../../api/preferences";
import { DataTable } from "../../../components/admin/DataTable";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { createClientId } from "../../../utils/clientId";
import { SshCommandsDrawer } from "./SshCommandsDrawer";
import { SSH_TERMINAL_STAGE_ID, TerminalScrollbar } from "./TerminalScrollbar";
import {
  SSH_COMMANDS_PREFERENCE_KEY,
  type SshQuickCommand,
  normalizeSshCommands,
  sshCommandInput,
  sshConnectInput,
  toSshCommandsPreference,
} from "./sshCommands";
import {
  MAX_AUTO_RECONNECT_ATTEMPTS,
  type TerminalStatus,
  forgetMissingServerSessions,
  isSessionGone,
  reconnectDelay,
  statusOverlay,
} from "./sshSession";
import "./ssh.css";
import { t } from "../../../i18n";

type ServerTerminalMessage = {
  type: string;
  data?: string;
};

type SshSession = {
  id: string;
  serverSessionId?: string;
  targetKey: string;
  status: TerminalStatus;
  terminalSize: { cols: number; rows: number };
  /** Last connection error, shown on the status overlay. */
  errorMessage?: string;
  /** Set while an automatic reconnect attempt is running. */
  reconnectAttempt?: number;
  /** Tab name chosen by the user; the target name otherwise. */
  title?: string;
};

/** Longest tab name, matching the server's limit. */
const MAX_TAB_TITLE = 40;

type SpecialKey = {
  label: string;
  data: string;
};

type SessionRuntime = {
  terminal: Terminal;
  fitAddon: FitAddon;
  inputDisposable: IDisposable;
  socket: WebSocket | null;
  host: HTMLDivElement | null;
  resizeObserver: ResizeObserver | null;
};

type InitialTerminalState = {
  sessions: SshSession[];
  activeSessionId: string;
};

const DEFAULT_TERMINAL_SIZE = { cols: 120, rows: 32 };
const specialKeys: SpecialKey[] = [
  { label: "Tab", data: "\t" },
  { label: "Esc", data: "\x1b" },
  { label: "↑", data: "\x1b[A" },
  { label: "↓", data: "\x1b[B" },
  { label: "←", data: "\x1b[D" },
  { label: "→", data: "\x1b[C" },
  { label: "Ctrl-C", data: "\x03" },
  { label: "Ctrl-D", data: "\x04" },
  { label: "Ctrl-L", data: "\x0c" },
  { label: "Enter", data: "\r" },
];
const sshTextExtensions = new Set([
  "txt",
  "md",
  "markdown",
  "json",
  "yaml",
  "yml",
  "toml",
  "xml",
  "csv",
  "log",
  "ini",
  "conf",
  "rs",
  "js",
  "jsx",
  "ts",
  "tsx",
  "css",
  "html",
  "sh",
  "sql",
]);

function sshPreviewKind(record: SshFileRecord) {
  const extension = record.extension?.toLowerCase() ?? "";
  if (sshTextExtensions.has(extension)) {
    return "text";
  }
  if (["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"].includes(extension)) {
    return "image";
  }
  if (["mp4", "webm", "mov", "m4v", "ogv"].includes(extension)) {
    return "video";
  }
  if (["mp3", "wav", "ogg", "m4a", "aac", "flac"].includes(extension)) {
    return "audio";
  }
  if (extension === "pdf") {
    return "pdf";
  }
  return "unknown";
}
const sshAutoConnectKey = "gpt-images-admin-ssh-auto-connect";
const sshTargetKeyStorageKey = "gpt-images-admin-ssh-target";
const sshSessionsStorageKey = "gpt-images-admin-ssh-sessions";
const sshActiveSessionStorageKey = "gpt-images-admin-ssh-active-session";
const sshMobileToolsStorageKey = "gpt-images-admin-ssh-mobile-tools";

/** Whether the phone key bar and quick commands were left expanded. */
function loadMobileToolsOpen() {
  try {
    return localStorage.getItem(sshMobileToolsStorageKey) === "1";
  } catch {
    return false;
  }
}

/** Command bar text as terminal input: a blank line is just Enter. */
function commandLineInput(text: string) {
  return text.trim() === "" ? "\r" : `${text.replace(/\r?\n/g, "\r")}\r`;
}

function loadPersistedSessions(): SshSession[] {
  if (typeof localStorage === "undefined") {
    return [];
  }
  try {
    const raw = localStorage.getItem(sshSessionsStorageKey);
    if (!raw) {
      return [];
    }
    const sessions = JSON.parse(raw) as Partial<SshSession>[];
    return sessions
      .filter((session) => typeof session?.id === "string")
      .map((session) => ({
        id: session.id as string,
        serverSessionId:
          typeof session.serverSessionId === "string"
            ? session.serverSessionId
            : undefined,
        targetKey:
          typeof session.targetKey === "string" && session.targetKey.trim()
            ? session.targetKey
            : "local-shell",
        title:
          typeof session.title === "string" && session.title.trim()
            ? session.title
            : undefined,
        status: "idle",
        terminalSize: {
          cols:
            typeof session.terminalSize?.cols === "number"
              ? session.terminalSize.cols
              : DEFAULT_TERMINAL_SIZE.cols,
          rows:
            typeof session.terminalSize?.rows === "number"
              ? session.terminalSize.rows
              : DEFAULT_TERMINAL_SIZE.rows,
        },
      }));
  } catch {
    return [];
  }
}

function persistSessions(sessions: SshSession[], activeSessionId: string) {
  if (typeof localStorage === "undefined") {
    return;
  }
  localStorage.setItem(
    sshSessionsStorageKey,
    JSON.stringify(
      sessions.map((session) => ({
        id: session.id,
        serverSessionId: session.serverSessionId,
        targetKey: session.targetKey,
        title: session.title,
        terminalSize: session.terminalSize,
      })),
    ),
  );
  localStorage.setItem(sshActiveSessionStorageKey, activeSessionId);
}

async function fetchQuickCommands() {
  return normalizeSshCommands(
    (await fetchPreference<unknown>(SSH_COMMANDS_PREFERENCE_KEY)).value,
  );
}

function statusLabel(status: TerminalStatus) {
  if (status === "connected") {
    return t("已连接");
  }
  if (status === "connecting") {
    return t("连接中");
  }
  if (status === "closed") {
    return t("已关闭");
  }
  if (status === "detached") {
    return t("已断开");
  }
  if (status === "error") {
    return t("异常");
  }
  return t("未连接");
}

function sessionId() {
  return createClientId("ssh-session");
}

function formatBytes(value: number) {
  if (value < 1024) {
    return `${value} B`;
  }
  const units = ["KB", "MB", "GB", "TB"];
  let size = value / 1024;
  let unitIndex = 0;
  while (size >= 1024 && unitIndex < units.length - 1) {
    size /= 1024;
    unitIndex += 1;
  }
  return `${size.toFixed(size >= 10 ? 1 : 2)} ${units[unitIndex]}`;
}

function terminalBufferText(terminal: Terminal) {
  const buffer = terminal.buffer.active;
  const lines: string[] = [];

  for (let index = 0; index < buffer.length; index += 1) {
    const line = buffer.getLine(index);
    if (!line) {
      continue;
    }
    const text = line.translateToString(true);
    if (line.isWrapped && lines.length > 0) {
      lines[lines.length - 1] += text;
    } else {
      lines.push(text);
    }
  }

  while (lines.at(-1) === "") {
    lines.pop();
  }
  return lines.join("\n");
}

async function writeClipboardText(text: string) {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return;
    }
  } catch {
    // LAN deployments often run over HTTP, where the Clipboard API is blocked.
  }

  const textarea = document.createElement("textarea");
  textarea.value = text;
  textarea.readOnly = true;
  textarea.style.position = "fixed";
  textarea.style.inset = "0 auto auto -9999px";
  textarea.style.opacity = "0";
  document.body.appendChild(textarea);
  textarea.focus({ preventScroll: true });
  textarea.select();
  textarea.setSelectionRange(0, text.length);
  const copied = document.execCommand("copy");
  textarea.remove();
  if (!copied) {
    throw new Error(t("当前浏览器不允许读取剪贴板"));
  }
}

type SshTerminalHostProps = {
  sessionId: string;
  active: boolean;
  onBind: (sessionId: string, host: HTMLDivElement | null) => void;
  onFocus: (sessionId: string) => void;
};

const SshTerminalHost = memo(function SshTerminalHost({
  sessionId,
  active,
  onBind,
  onFocus,
}: SshTerminalHostProps) {
  const bindRef = useCallback(
    (host: HTMLDivElement | null) => {
      onBind(sessionId, host);
    },
    [onBind, sessionId],
  );

  const handleMouseDown = useCallback(() => {
    onFocus(sessionId);
  }, [onFocus, sessionId]);

  return (
    <div
      ref={bindRef}
      className="ssh-terminal-host"
      onMouseDown={handleMouseDown}
      style={{ display: active ? "block" : "none" }}
    />
  );
});

function loadInitialTerminalState(): InitialTerminalState {
  const persistedSessions = loadPersistedSessions();
  if (persistedSessions.length > 0) {
    const persistedActiveSessionId = localStorage.getItem(
      sshActiveSessionStorageKey,
    );
    const activeSessionId =
      persistedActiveSessionId &&
      persistedSessions.some(
        (session) => session.id === persistedActiveSessionId,
      )
        ? persistedActiveSessionId
        : persistedSessions[0].id;

    return { sessions: persistedSessions, activeSessionId };
  }

  const firstSession: SshSession = {
    id: sessionId(),
    targetKey: localStorage.getItem(sshTargetKeyStorageKey) ?? "local-shell",
    status: "idle",
    terminalSize: DEFAULT_TERMINAL_SIZE,
  };

  return { sessions: [firstSession], activeSessionId: firstSession.id };
}

export function SshPage({ visible = true }: { visible?: boolean }) {
  const fullscreen = useRemoteFullscreen(visible);
  const pageRef = useRef<HTMLDivElement | null>(null);
  const workspaceRef = useRef<HTMLDivElement | null>(null);
  const runtimeMapRef = useRef(new Map<string, SessionRuntime>());
  const hostMapRef = useRef(new Map<string, HTMLDivElement | null>());
  const autoConnectAttemptedRef = useRef(false);
  const reconnectTimersRef = useRef(new Map<string, number>());
  const reconnectAttemptsRef = useRef(new Map<string, number>());
  const connectRef = useRef<(sessionId: string) => Promise<void>>(
    async () => {},
  );
  const visibleRef = useRef(visible);
  const [initialState] = useState(loadInitialTerminalState);
  const [sessions, setSessions] = useState<SshSession[]>(initialState.sessions);
  const [activeSessionId, setActiveSessionId] = useState<string>(
    initialState.activeSessionId,
  );
  const sessionsRef = useRef(sessions);
  sessionsRef.current = sessions;
  const [fileBrowserSession, setFileBrowserSession] =
    useState<SshSession | null>(null);
  const [fileBrowserPath, setFileBrowserPath] = useState<string>();
  const [mobileControlsOpen, setMobileControlsOpen] = useState(false);
  const [commandText, setCommandText] = useState("");
  const [commandEditorOpen, setCommandEditorOpen] = useState(false);
  const [renaming, setRenaming] = useState<{
    sessionId: string;
    value: string;
  } | null>(null);
  const [renameSaving, setRenameSaving] = useState(false);
  const [mobileToolsOpen, setMobileToolsOpen] = useState(loadMobileToolsOpen);
  const [commandsOpen, setCommandsOpen] = useState(false);
  const [pasteOpen, setPasteOpen] = useState(false);
  const [pasteText, setPasteText] = useState("");
  const [copySheetText, setCopySheetText] = useState<string | null>(null);

  const [filePreviewing, setFilePreviewing] = useState<SshFileRecord | null>(
    null,
  );
  const [filePreviewUrl, setFilePreviewUrl] = useState<string>();
  const [filePreviewText, setFilePreviewText] = useState<string>();
  const [filePreviewError, setFilePreviewError] = useState<string>();
  const [filePreviewLoading, setFilePreviewLoading] = useState(false);

  useEffect(() => {
    return () => {
      if (filePreviewUrl) {
        URL.revokeObjectURL(filePreviewUrl);
      }
    };
  }, [filePreviewUrl]);

  const targetsQuery = useQuery({
    queryKey: ["admin-ssh-targets"],
    queryFn: fetchSshTargets,
  });
  const queryClient = useQueryClient();
  const quickCommandsQueryKey = [
    "user-preference",
    SSH_COMMANDS_PREFERENCE_KEY,
  ];
  const quickCommandsQuery = useQuery({
    queryKey: quickCommandsQueryKey,
    queryFn: fetchQuickCommands,
  });
  const quickCommands = quickCommandsQuery.data ?? [];
  const saveQuickCommandsMutation = useMutation({
    mutationFn: (commands: SshQuickCommand[]) =>
      savePreference(
        SSH_COMMANDS_PREFERENCE_KEY,
        toSshCommandsPreference(commands),
      ),
  });
  const saveQuickCommands = async (commands: SshQuickCommand[]) => {
    try {
      const record = await saveQuickCommandsMutation.mutateAsync(commands);
      queryClient.setQueryData(
        quickCommandsQueryKey,
        normalizeSshCommands(record.value),
      );
      return true;
    } catch (error) {
      reportError(
        error instanceof Error ? error.message : t("保存失败"),
        error,
      );
      return false;
    }
  };
  const sessionsQuery = useQuery({
    queryKey: ["admin-ssh-sessions"],
    queryFn: fetchSshSessions,
    refetchInterval: 5000,
  });
  const createSessionMutation = useMutation({ mutationFn: createSshSession });
  const ticketMutation = useMutation({ mutationFn: createSshSessionTicket });
  const closeSessionMutation = useMutation({ mutationFn: closeSshSession });
  const sshFilesQuery = useQuery({
    queryKey: [
      "admin-ssh-session-files",
      fileBrowserSession?.serverSessionId,
      fileBrowserPath,
    ],
    enabled: Boolean(fileBrowserSession?.serverSessionId),
    queryFn: () =>
      fetchSshSessionFiles({
        sessionId: fileBrowserSession?.serverSessionId ?? "",
        path: fileBrowserPath,
      }),
  });

  const activeSession = useMemo(
    () =>
      sessions.find((session) => session.id === activeSessionId) ??
      sessions[0] ??
      null,
    [activeSessionId, sessions],
  );

  useEffect(() => {
    visibleRef.current = visible;
  }, [visible]);

  // The terminal window fills the space left below the admin header.
  useLayoutEffect(() => {
    const workspace = workspaceRef.current;
    if (!workspace || !visible) {
      return;
    }
    const measure = () => {
      const top = Math.max(
        0,
        Math.round(workspace.getBoundingClientRect().top),
      );
      workspace.style.setProperty("--ssh-workspace-top", `${top}px`);
    };
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [visible]);

  // On phones the terminal takes the whole screen; the admin chrome is
  // hidden via this class (see ssh.css) instead of fighting stacking contexts.
  useEffect(() => {
    if (!visible) {
      return;
    }
    document.body.classList.add("ssh-terminal-open");
    return () => document.body.classList.remove("ssh-terminal-open");
  }, [visible]);

  useEffect(() => {
    if (
      sessions.length > 0 &&
      !sessions.some((session) => session.id === activeSessionId)
    ) {
      setActiveSessionId(sessions[0].id);
    }
  }, [activeSessionId, sessions]);

  useEffect(() => {
    persistSessions(sessions, activeSessionId);
  }, [activeSessionId, sessions]);

  const setAutoConnect = useCallback((enabled: boolean, targetKey?: string) => {
    if (enabled) {
      localStorage.setItem(sshAutoConnectKey, "1");
      if (targetKey) {
        localStorage.setItem(sshTargetKeyStorageKey, targetKey);
      }
      return;
    }

    localStorage.removeItem(sshAutoConnectKey);
  }, []);

  const updateSession = useCallback(
    (sessionIdValue: string, updater: (session: SshSession) => SshSession) => {
      setSessions((current) =>
        current.map((session) =>
          session.id === sessionIdValue ? updater(session) : session,
        ),
      );
    },
    [],
  );

  const cleanupSocket = useCallback((socket?: WebSocket | null) => {
    if (!socket) {
      return;
    }
    socket.onopen = null;
    socket.onmessage = null;
    socket.onerror = null;
    socket.onclose = null;
    if (
      socket.readyState === WebSocket.OPEN ||
      socket.readyState === WebSocket.CONNECTING
    ) {
      socket.close();
    }
  }, []);

  const disconnectSession = useCallback(
    (sessionIdValue: string, preserveAutoConnect = false) => {
      const timer = reconnectTimersRef.current.get(sessionIdValue);
      if (timer) {
        window.clearTimeout(timer);
        reconnectTimersRef.current.delete(sessionIdValue);
      }
      const runtime = runtimeMapRef.current.get(sessionIdValue);
      if (runtime) {
        cleanupSocket(runtime.socket);
        runtime.socket = null;
      }
      if (!preserveAutoConnect) {
        setAutoConnect(false);
      }
      updateSession(sessionIdValue, (session) => ({
        ...session,
        status: session.serverSessionId ? "detached" : "closed",
      }));
    },
    [cleanupSocket, setAutoConnect, updateSession],
  );

  const destroySessionRuntime = useCallback(
    (sessionIdValue: string, forgetHost = true) => {
      const runtime = runtimeMapRef.current.get(sessionIdValue);
      if (!runtime) {
        return;
      }
      cleanupSocket(runtime.socket);
      runtime.resizeObserver?.disconnect();
      runtime.inputDisposable.dispose();
      runtime.terminal.dispose();
      runtimeMapRef.current.delete(sessionIdValue);
      if (forgetHost) {
        hostMapRef.current.delete(sessionIdValue);
      }
    },
    [cleanupSocket],
  );

  const fitTerminal = useCallback(
    (sessionIdValue: string, notifySocket = true) => {
      const runtime = runtimeMapRef.current.get(sessionIdValue);
      if (!runtime) {
        return DEFAULT_TERMINAL_SIZE;
      }
      if (!visibleRef.current) {
        return {
          cols: runtime.terminal.cols || DEFAULT_TERMINAL_SIZE.cols,
          rows: runtime.terminal.rows || DEFAULT_TERMINAL_SIZE.rows,
        };
      }
      const previous = {
        cols: runtime.terminal.cols,
        rows: runtime.terminal.rows,
      };
      try {
        runtime.fitAddon.fit();
      } catch {
        return DEFAULT_TERMINAL_SIZE;
      }
      const nextSize = {
        cols: runtime.terminal.cols,
        rows: runtime.terminal.rows,
      };
      // Pixel-only changes (e.g. a phone's toolbar sliding while scrolling)
      // must not make the shell redraw.
      const changed =
        previous.cols !== nextSize.cols || previous.rows !== nextSize.rows;
      updateSession(sessionIdValue, (session) =>
        session.terminalSize.cols === nextSize.cols &&
        session.terminalSize.rows === nextSize.rows
          ? session
          : { ...session, terminalSize: nextSize },
      );
      if (
        notifySocket &&
        changed &&
        runtime.socket?.readyState === WebSocket.OPEN
      ) {
        runtime.socket.send(JSON.stringify({ type: "resize", ...nextSize }));
      }
      return nextSize;
    },
    [updateSession],
  );

  const createSession = useCallback(
    (targetKey?: string) => {
      const nextSession: SshSession = {
        id: sessionId(),
        targetKey: targetKey ?? activeSession?.targetKey ?? "local-shell",
        status: "idle",
        terminalSize: DEFAULT_TERMINAL_SIZE,
      };
      setSessions((current) => [...current, nextSession]);
      setActiveSessionId(nextSession.id);
    },
    [activeSession?.targetKey],
  );

  const mountTerminal = useCallback(
    (sessionIdValue: string, runtime: SessionRuntime, host: HTMLDivElement) => {
      runtime.host = host;
      runtime.resizeObserver?.disconnect();
      runtime.resizeObserver = null;
      if (runtime.terminal.element) {
        // The host element was re-created: move the existing terminal into
        // it, otherwise output keeps rendering into a detached node.
        if (runtime.terminal.element.parentElement !== host) {
          host.replaceChildren(runtime.terminal.element);
        }
      } else {
        host.innerHTML = "";
        runtime.terminal.open(host);
        // Drawing on the GPU keeps scrolling smooth; the default DOM renderer
        // rebuilds every visible row on each scroll step.
        try {
          const webgl = new WebglAddon();
          webgl.onContextLoss(() => webgl.dispose());
          runtime.terminal.loadAddon(webgl);
        } catch {
          // No WebGL (old browser, GPU disabled): the DOM renderer stays.
        }
        // Mobile keyboards otherwise capitalise, autocorrect and hold back
        // characters as suggestions, so typed commands never reach the shell.
        const textarea = runtime.terminal.textarea;
        if (textarea) {
          textarea.setAttribute("autocapitalize", "off");
          textarea.setAttribute("autocorrect", "off");
          textarea.setAttribute("autocomplete", "off");
          textarea.setAttribute("spellcheck", "false");
          textarea.setAttribute("enterkeyhint", "send");
        }
      }
      runtime.terminal.focus();
      if (typeof ResizeObserver !== "undefined") {
        runtime.resizeObserver = new ResizeObserver(() => {
          fitTerminal(sessionIdValue);
        });
        runtime.resizeObserver.observe(host);
      }
      window.requestAnimationFrame(() => {
        fitTerminal(sessionIdValue, false);
        runtime.terminal.focus();
      });
    },
    [fitTerminal],
  );

  const closeSession = useCallback(
    (targetSessionId: string) => {
      if (sessions.length <= 1) {
        return;
      }
      disconnectSession(targetSessionId, true);
      destroySessionRuntime(targetSessionId);
      const remaining = sessions.filter(
        (session) => session.id !== targetSessionId,
      );
      setSessions(remaining);
      if (activeSessionId === targetSessionId) {
        setActiveSessionId(remaining[remaining.length - 1]?.id ?? "");
      }
    },
    [activeSessionId, destroySessionRuntime, disconnectSession, sessions],
  );

  const closeSharedSession = useCallback(
    async (session: SshSession) => {
      if (!session.serverSessionId) {
        closeSession(session.id);
        return;
      }
      disconnectSession(session.id, true);
      await closeSessionMutation.mutateAsync(session.serverSessionId);
      updateSession(session.id, (current) => ({
        ...current,
        status: "closed",
      }));
      void sessionsQuery.refetch();
    },
    [
      closeSession,
      closeSessionMutation,
      disconnectSession,
      sessionsQuery,
      updateSession,
    ],
  );

  const bindHost = useCallback(
    (sessionIdValue: string, host: HTMLDivElement | null) => {
      hostMapRef.current.set(sessionIdValue, host);
      const runtime = runtimeMapRef.current.get(sessionIdValue);
      if (!runtime) {
        return;
      }
      if (!host) {
        runtime.resizeObserver?.disconnect();
        runtime.resizeObserver = null;
        runtime.host = null;
        return;
      }
      if (
        runtime.host !== host ||
        runtime.terminal.element?.parentElement !== host
      ) {
        mountTerminal(sessionIdValue, runtime, host);
      }
    },
    [mountTerminal],
  );

  const focusTerminal = useCallback((sessionIdValue: string) => {
    runtimeMapRef.current.get(sessionIdValue)?.terminal.focus();
  }, []);

  const getActiveTerminal = useCallback(
    () => runtimeMapRef.current.get(activeSessionId)?.terminal,
    [activeSessionId],
  );

  const sendTerminalInput = useCallback(
    (sessionIdValue: string, data: string, focusTerminal = true) => {
      const runtime = runtimeMapRef.current.get(sessionIdValue);
      if (runtime?.socket?.readyState !== WebSocket.OPEN) {
        message.warning(t("终端未连接，请先接入会话"));
        return false;
      }
      runtime.socket.send(JSON.stringify({ type: "input", data }));
      runtime.terminal.scrollToBottom();
      if (focusTerminal) {
        runtime.terminal.focus();
      }
      return true;
    },
    [],
  );

  const pasteIntoTerminal = useCallback(
    async (sessionIdValue: string) => {
      try {
        // Only available on HTTPS/localhost and after the user allows it.
        const text = window.isSecureContext
          ? await navigator.clipboard?.readText()
          : undefined;
        if (text) {
          sendTerminalInput(sessionIdValue, text);
          return;
        }
      } catch {
        // Fall back to a text box the user can long-press paste into.
      }
      setPasteText("");
      setPasteOpen(true);
    },
    [sendTerminalInput],
  );

  const openCopySheet = useCallback((sessionIdValue: string) => {
    const runtime = runtimeMapRef.current.get(sessionIdValue);
    if (!runtime) {
      message.warning(t("终端尚未就绪"));
      return;
    }
    const text = runtime.terminal.hasSelection()
      ? runtime.terminal.getSelection()
      : terminalBufferText(runtime.terminal);
    setCopySheetText(text);
  }, []);

  const copyTerminalContent = useCallback(async (sessionIdValue: string) => {
    const runtime = runtimeMapRef.current.get(sessionIdValue);
    if (!runtime) {
      message.warning(t("终端尚未就绪"));
      return;
    }

    const selected = runtime.terminal.hasSelection();
    const text = selected
      ? runtime.terminal.getSelection()
      : terminalBufferText(runtime.terminal);
    if (!text) {
      message.info(t("终端中暂无可复制内容"));
      runtime.terminal.focus();
      return;
    }

    try {
      await writeClipboardText(text);
      message.success(selected ? t("已复制选中内容") : t("已复制终端内容"));
    } catch (error) {
      reportError(
        error instanceof Error ? error.message : t("复制失败"),
        error,
      );
    } finally {
      runtime.terminal.focus();
    }
  }, []);

  useLayoutEffect(() => {
    for (const session of sessions) {
      if (runtimeMapRef.current.has(session.id)) {
        continue;
      }
      const terminal = new Terminal({
        cursorBlink: true,
        convertEol: true,
        rightClickSelectsWord: true,
        scrollOnUserInput: true,
        // Mouse wheel scrolls glide instead of jumping several lines.
        smoothScrollDuration: 100,
        // The server sends the configured limit on connect; this matches
        // its default (no limit of its own, at most 100000 lines).
        scrollback: 100_000,
        fontFamily:
          'Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace',
        fontSize: 13,
        theme: {
          background: "#050505",
          foreground: "#f5f5f5",
          cursor: "#ffffff",
          selectionBackground: "#334155",
        },
      });
      const fitAddon = new FitAddon();
      terminal.loadAddon(fitAddon);
      terminal.attachCustomKeyEventHandler((event) => {
        const isCopyShortcut =
          (event.ctrlKey || event.metaKey) &&
          !event.altKey &&
          event.key.toLowerCase() === "c";
        if (!isCopyShortcut || !terminal.hasSelection()) {
          return true;
        }
        if (event.type === "keydown") {
          void copyTerminalContent(session.id);
        }
        return false;
      });
      const inputDisposable = terminal.onData((data) => {
        const runtime = runtimeMapRef.current.get(session.id);
        if (runtime?.socket?.readyState === WebSocket.OPEN) {
          runtime.socket.send(JSON.stringify({ type: "input", data }));
        }
      });
      const host = hostMapRef.current.get(session.id) ?? null;
      const runtime: SessionRuntime = {
        terminal,
        fitAddon,
        inputDisposable,
        socket: null,
        host: null,
        resizeObserver: null,
      };
      runtimeMapRef.current.set(session.id, runtime);
      if (host) {
        mountTerminal(session.id, runtime, host);
      }
    }
  }, [copyTerminalContent, mountTerminal, sessions]);

  useEffect(() => {
    return () => {
      // Keep host elements: React may re-run effects without re-binding
      // refs (StrictMode, fast refresh), and the next runtime must find them.
      for (const sessionIdValue of [...runtimeMapRef.current.keys()]) {
        destroySessionRuntime(sessionIdValue, false);
      }
    };
  }, [destroySessionRuntime]);

  useEffect(() => {
    const viewport = window.visualViewport;
    let animationFrame = 0;
    let lastHeight = -1;
    let lastOffsetTop = -1;

    const syncViewport = () => {
      window.cancelAnimationFrame(animationFrame);
      animationFrame = window.requestAnimationFrame(() => {
        const height = Math.round(viewport?.height ?? window.innerHeight);
        const offsetTop = Math.round(viewport?.offsetTop ?? 0);
        // Viewport scroll events fire all through a touch scroll; only a real
        // change (keyboard, rotation) needs a refit.
        if (height === lastHeight && offsetTop === lastOffsetTop) {
          return;
        }
        lastHeight = height;
        lastOffsetTop = offsetTop;
        const page = pageRef.current;
        if (page) {
          page.style.setProperty("--ssh-viewport-height", `${height}px`);
          page.style.setProperty("--ssh-viewport-offset-top", `${offsetTop}px`);
        }
        if (!activeSessionId) {
          return;
        }
        const terminal = runtimeMapRef.current.get(activeSessionId)?.terminal;
        const buffer = terminal?.buffer.active;
        // Keeps the prompt above a keyboard that just opened, but leaves
        // someone reading the scrollback where they are.
        const atBottom = !buffer || buffer.viewportY >= buffer.baseY;
        fitTerminal(activeSessionId);
        if (atBottom) {
          terminal?.scrollToBottom();
        }
      });
    };

    syncViewport();
    window.addEventListener("resize", syncViewport);
    window.addEventListener("orientationchange", syncViewport);
    viewport?.addEventListener("resize", syncViewport);
    viewport?.addEventListener("scroll", syncViewport);
    return () => {
      window.cancelAnimationFrame(animationFrame);
      window.removeEventListener("resize", syncViewport);
      window.removeEventListener("orientationchange", syncViewport);
      viewport?.removeEventListener("resize", syncViewport);
      viewport?.removeEventListener("scroll", syncViewport);
    };
  }, [activeSessionId, fitTerminal]);

  useEffect(() => {
    if (!targetsQuery.data?.length) {
      return;
    }
    setSessions((current) =>
      current.map((session) => {
        if (
          targetsQuery.data?.some((target) => target.key === session.targetKey)
        ) {
          return session;
        }
        return { ...session, targetKey: targetsQuery.data[0].key };
      }),
    );
  }, [targetsQuery.data]);

  useEffect(() => {
    if (!sessionsQuery.data) {
      return;
    }
    const serverSessionIds = new Set(sessionsQuery.data.map((item) => item.id));
    setSessions((current) => {
      let next = forgetMissingServerSessions(
        current,
        serverSessionIds,
        (session) => Boolean(runtimeMapRef.current.get(session.id)?.socket),
      ).map((session) => {
        const serverSession = sessionsQuery.data.find(
          (item) => item.id === session.serverSessionId,
        );
        if (!serverSession) {
          return session;
        }
        return {
          ...session,
          targetKey: serverSession.target_key,
          // The server keeps the name, so every device shows the same one.
          title: serverSession.title ?? undefined,
          status:
            serverSession.status === "closed"
              ? "closed"
              : runtimeMapRef.current.get(session.id)?.socket
                ? session.status
                : "detached",
          terminalSize: {
            cols: serverSession.cols,
            rows: serverSession.rows,
          },
        } as SshSession;
      });
      for (const serverSession of sessionsQuery.data) {
        if (
          next.some((session) => session.serverSessionId === serverSession.id)
        ) {
          continue;
        }
        next = [
          ...next,
          {
            id: sessionId(),
            serverSessionId: serverSession.id,
            targetKey: serverSession.target_key,
            title: serverSession.title ?? undefined,
            status: serverSession.status === "closed" ? "closed" : "detached",
            terminalSize: {
              cols: serverSession.cols,
              rows: serverSession.rows,
            },
          },
        ];
      }
      return next;
    });
  }, [sessionsQuery.data]);

  useEffect(() => {
    if (!activeSession?.targetKey) {
      return;
    }
    localStorage.setItem(sshTargetKeyStorageKey, activeSession.targetKey);
  }, [activeSession?.targetKey]);

  const scheduleReconnect = useCallback(
    (sessionIdValue: string) => {
      const attempt =
        (reconnectAttemptsRef.current.get(sessionIdValue) ?? 0) + 1;
      if (
        attempt > MAX_AUTO_RECONNECT_ATTEMPTS ||
        document.visibilityState !== "visible"
      ) {
        return;
      }
      reconnectAttemptsRef.current.set(sessionIdValue, attempt);
      updateSession(sessionIdValue, (current) => ({
        ...current,
        status: "connecting",
        reconnectAttempt: attempt,
      }));
      const timer = window.setTimeout(
        () => {
          reconnectTimersRef.current.delete(sessionIdValue);
          void connectRef.current(sessionIdValue);
        },
        reconnectDelay(attempt - 1),
      );
      reconnectTimersRef.current.set(sessionIdValue, timer);
    },
    [updateSession],
  );

  const connectSession = useCallback(
    async (sessionIdValue: string) => {
      const session = sessions.find((item) => item.id === sessionIdValue);
      if (!session?.targetKey) {
        showValidationHint(t("请先选择 SSH 目标"));
        return;
      }
      const runtime = runtimeMapRef.current.get(sessionIdValue);
      if (!runtime) {
        reportError(t("终端尚未就绪，请稍后再试"));
        return;
      }
      const reconnectAttempt = reconnectAttemptsRef.current.get(sessionIdValue);
      disconnectSession(sessionIdValue, true);
      updateSession(sessionIdValue, (current) => ({
        ...current,
        status: "connecting",
        errorMessage: undefined,
        reconnectAttempt,
      }));
      const size = fitTerminal(sessionIdValue, false);
      // Set when this connect opens a new shell, which then gets the
      // "run on connect" commands; reattaching an existing one does not.
      let runConnectCommands = false;
      const createServerSession = async () => {
        runConnectCommands = true;
        return (
          await createSessionMutation.mutateAsync({
            target_key: session.targetKey,
            cols: size.cols,
            rows: size.rows,
            title: session.title,
          })
        ).id;
      };
      try {
        // A session whose shell exited cannot be resumed; start a new one.
        let serverSessionId =
          session.status !== "closed" ? session.serverSessionId : undefined;
        if (!serverSessionId) {
          serverSessionId = await createServerSession();
        }
        let ticket: Awaited<ReturnType<typeof ticketMutation.mutateAsync>>;
        try {
          ticket = await ticketMutation.mutateAsync(serverSessionId);
        } catch (error) {
          if (!isSessionGone(error)) {
            throw error;
          }
          // The server restarted or the session ended: recreate it silently.
          runtime.terminal.writeln(
            t("\r\n\u001b[90m原会话已失效，已自动新建连接\u001b[0m"),
          );
          serverSessionId = await createServerSession();
          ticket = await ticketMutation.mutateAsync(serverSessionId);
        }
        setAutoConnect(true, session.targetKey);
        updateSession(sessionIdValue, (current) => ({
          ...current,
          serverSessionId,
        }));
        const socket = new WebSocket(
          buildSshSessionWebSocketUrl(serverSessionId, ticket.ticket),
        );
        runtime.socket = socket;
        // Set when the server reports the session ended or failed, so the
        // close that follows is not treated as a dropped connection.
        let ended = false;
        socket.onopen = () => {
          const currentRuntime = runtimeMapRef.current.get(sessionIdValue);
          if (currentRuntime?.socket !== socket) {
            return;
          }
          const nextSize = fitTerminal(sessionIdValue, false);
          socket.send(JSON.stringify({ type: "resize", ...nextSize }));
          currentRuntime.terminal.focus();
        };
        socket.onmessage = (event) => {
          const currentRuntime = runtimeMapRef.current.get(sessionIdValue);
          if (!currentRuntime) {
            return;
          }
          try {
            const payload = JSON.parse(event.data) as ServerTerminalMessage;
            if (payload.type === "output") {
              currentRuntime.terminal.write(payload.data ?? "");
              // The shell printed something, so it is up and reading input.
              if (runConnectCommands) {
                runConnectCommands = false;
                // The list may still be loading when the page auto-connects.
                void queryClient
                  .ensureQueryData({
                    queryKey: ["user-preference", SSH_COMMANDS_PREFERENCE_KEY],
                    queryFn: fetchQuickCommands,
                  })
                  .then((commands) => {
                    const input = sshConnectInput(commands);
                    if (input && socket.readyState === WebSocket.OPEN) {
                      socket.send(
                        JSON.stringify({ type: "input", data: input }),
                      );
                    }
                  })
                  .catch(() => {});
              }
            } else if (payload.type === "connected") {
              reconnectAttemptsRef.current.delete(sessionIdValue);
              // The server replays everything it kept right after this, so
              // a reconnect rebuilds the same screen instead of a copy.
              currentRuntime.terminal.reset();
              updateSession(sessionIdValue, (current) => ({
                ...current,
                status: "connected",
                errorMessage: undefined,
                reconnectAttempt: undefined,
              }));
              currentRuntime.terminal.focus();
            } else if (payload.type === "scrollback") {
              // `ssh_manager.scrollback_lines`, before the replay arrives.
              const lines = Number(payload.data);
              if (Number.isInteger(lines) && lines > 0) {
                currentRuntime.terminal.options.scrollback = lines;
              }
            } else if (payload.type === "closed") {
              ended = true;
              reconnectAttemptsRef.current.delete(sessionIdValue);
              updateSession(sessionIdValue, (current) => ({
                ...current,
                status: "closed",
                reconnectAttempt: undefined,
              }));
            } else if (payload.type === "error") {
              ended = true;
              updateSession(sessionIdValue, (current) => ({
                ...current,
                status: "error",
                errorMessage: payload.data ?? t("终端连接异常"),
                reconnectAttempt: undefined,
              }));
            }
          } catch {
            currentRuntime.terminal.write(String(event.data));
          }
        };
        socket.onerror = () => {
          // `onclose` always follows and decides whether to reconnect.
        };
        socket.onclose = () => {
          const currentRuntime = runtimeMapRef.current.get(sessionIdValue);
          if (currentRuntime?.socket !== socket) {
            return;
          }
          currentRuntime.socket = null;
          const latest = sessionsRef.current.find(
            (item) => item.id === sessionIdValue,
          );
          if (
            ended ||
            latest?.status === "closed" ||
            latest?.status === "error"
          ) {
            return;
          }
          updateSession(sessionIdValue, (current) => ({
            ...current,
            status: "detached",
            reconnectAttempt: undefined,
          }));
          // Unexpected drop (network change, phone sleeping): retry quietly.
          scheduleReconnect(sessionIdValue);
        };
        void sessionsQuery.refetch();
      } catch (error) {
        const errorMessage =
          error instanceof Error ? error.message : t("连接失败");
        updateSession(sessionIdValue, (current) => ({
          ...current,
          status: "error",
          errorMessage,
          reconnectAttempt: undefined,
        }));
        if (reconnectAttempt) {
          // Keep retrying a dropped connection before giving up.
          updateSession(sessionIdValue, (current) => ({
            ...current,
            status: "detached",
          }));
          scheduleReconnect(sessionIdValue);
          return;
        }
        setAutoConnect(false);
      }
    },
    [
      createSessionMutation,
      disconnectSession,
      fitTerminal,
      queryClient,
      scheduleReconnect,
      sessions,
      sessionsQuery,
      setAutoConnect,
      ticketMutation,
      updateSession,
    ],
  );

  useEffect(() => {
    connectRef.current = connectSession;
  }, [connectSession]);

  // Coming back to the tab or regaining network: resume dropped sessions.
  useEffect(() => {
    const resume = () => {
      if (document.visibilityState !== "visible" || !activeSession) {
        return;
      }
      const runtime = runtimeMapRef.current.get(activeSession.id);
      if (
        activeSession.status === "detached" &&
        activeSession.serverSessionId &&
        !runtime?.socket &&
        !reconnectTimersRef.current.has(activeSession.id) &&
        localStorage.getItem(sshAutoConnectKey) === "1"
      ) {
        reconnectAttemptsRef.current.delete(activeSession.id);
        void connectRef.current(activeSession.id);
      }
    };
    document.addEventListener("visibilitychange", resume);
    window.addEventListener("online", resume);
    return () => {
      document.removeEventListener("visibilitychange", resume);
      window.removeEventListener("online", resume);
    };
  }, [activeSession]);

  useEffect(() => {
    const timers = reconnectTimersRef.current;
    return () => {
      for (const timer of timers.values()) {
        window.clearTimeout(timer);
      }
      timers.clear();
    };
  }, []);

  useEffect(() => {
    if (
      autoConnectAttemptedRef.current ||
      localStorage.getItem(sshAutoConnectKey) !== "1" ||
      !activeSession ||
      targetsQuery.isLoading ||
      !targetsQuery.data?.some(
        (target) => target.key === activeSession.targetKey,
      )
    ) {
      return;
    }

    autoConnectAttemptedRef.current = true;
    void connectSession(activeSession.id);
  }, [
    activeSession,
    connectSession,
    targetsQuery.data,
    targetsQuery.isLoading,
  ]);

  const selectedTarget = targetsQuery.data?.find(
    (target) => target.key === activeSession?.targetKey,
  );

  const openFileBrowser = useCallback((session: SshSession) => {
    if (!session.serverSessionId) {
      message.warning(t("请先连接 SSH 会话"));
      return;
    }
    setFileBrowserSession(session);
    setFileBrowserPath(undefined);
  }, []);

  const closeFilePreview = useCallback(() => {
    setFilePreviewing(null);
    setFilePreviewText(undefined);
    setFilePreviewError(undefined);
    setFilePreviewLoading(false);
    setFilePreviewUrl((current) => {
      if (current) {
        URL.revokeObjectURL(current);
      }
      return undefined;
    });
  }, []);

  const openFilePreview = useCallback(
    async (record: SshFileRecord) => {
      if (!fileBrowserSession?.serverSessionId || record.is_dir) {
        return;
      }
      setFilePreviewing(record);
      setFilePreviewLoading(true);
      setFilePreviewError(undefined);
      setFilePreviewText(undefined);
      setFilePreviewUrl((current) => {
        if (current) {
          URL.revokeObjectURL(current);
        }
        return undefined;
      });
      try {
        const blob = await previewSshSessionFile({
          sessionId: fileBrowserSession.serverSessionId,
          path: record.path,
        });
        if (sshPreviewKind(record) === "text") {
          setFilePreviewText(await blob.text());
        } else {
          setFilePreviewUrl(URL.createObjectURL(blob));
        }
      } catch (error) {
        setFilePreviewError(
          error instanceof Error ? error.message : t("文件预览失败"),
        );
      } finally {
        setFilePreviewLoading(false);
      }
    },
    [fileBrowserSession?.serverSessionId],
  );

  const renderFilePreview = () => {
    if (filePreviewLoading) {
      return (
        <div className="material-preview-empty">
          <Spin tip={t("正在加载预览")} />
        </div>
      );
    }
    if (!filePreviewing) {
      return <Empty description={t("暂无预览内容")} />;
    }
    if (filePreviewError) {
      return <Empty description={filePreviewError} />;
    }
    const kind = sshPreviewKind(filePreviewing);
    if (kind === "text") {
      return <pre className="material-preview-text">{filePreviewText}</pre>;
    }
    if (!filePreviewUrl) {
      return <Empty description={t("暂无预览内容")} />;
    }
    if (kind === "image") {
      return (
        <img
          className="material-preview-image"
          src={filePreviewUrl}
          alt={filePreviewing.name}
        />
      );
    }
    if (kind === "video") {
      return (
        <video className="material-preview-frame" src={filePreviewUrl} controls>
          <track kind="captions" />
        </video>
      );
    }
    if (kind === "audio") {
      return (
        <div className="material-preview-empty">
          <audio
            className="material-preview-audio"
            src={filePreviewUrl}
            controls
          >
            <track kind="captions" />
          </audio>
        </div>
      );
    }
    if (kind === "pdf") {
      return (
        <iframe
          className="material-preview-frame"
          src={filePreviewUrl}
          title={filePreviewing.name}
        />
      );
    }
    return <Empty description={t("该文件类型暂不支持在线预览")} />;
  };

  const sshFileColumns: ColumnsType<SshFileRecord> = useMemo(
    () => [
      {
        title: t("名称"),
        dataIndex: "name",
        render: (name: string, record) =>
          record.is_dir ? (
            <Button type="link" onClick={() => setFileBrowserPath(record.path)}>
              <FolderOpenOutlined /> {name}
            </Button>
          ) : (
            <Typography.Text className="ssh-file-name">{name}</Typography.Text>
          ),
      },
      {
        title: t("类型"),
        width: 90,
        render: (_, record) =>
          record.is_dir ? t("目录") : record.extension || t("文件"),
      },
      {
        title: t("大小"),
        width: 110,
        render: (_, record) =>
          record.is_dir ? "-" : formatBytes(record.size_bytes),
      },
      {
        title: t("更新时间"),
        width: 190,
        render: (_, record) =>
          record.updated_at
            ? new Date(record.updated_at).toLocaleString()
            : "-",
      },
    ],
    [],
  );

  useEffect(() => {
    if (!activeSessionId || !visible) {
      return;
    }
    const runtime = runtimeMapRef.current.get(activeSessionId);
    if (!runtime?.host) {
      return;
    }
    window.requestAnimationFrame(() => {
      fitTerminal(activeSessionId, false);
      runtime.terminal.focus();
    });
  }, [activeSessionId, fitTerminal, visible]);

  const activeOverlay = activeSession
    ? statusOverlay(activeSession.status, {
        errorMessage: activeSession.errorMessage,
        reconnectAttempt: activeSession.reconnectAttempt,
      })
    : null;

  const targetLabel = !selectedTarget
    ? t("未选择目标")
    : selectedTarget.target_type === "local"
      ? t("本机 Shell")
      : `${selectedTarget.username}@${selectedTarget.host}:${selectedTarget.port ?? 22}`;
  const targetOptions = (targetsQuery.data ?? []).map((targetOption) => ({
    value: targetOption.key,
    label:
      targetOption.target_type === "local"
        ? targetOption.name
        : `${targetOption.name} (${targetOption.username}@${targetOption.host}:${targetOption.port ?? 22})`,
  }));
  const activeConnected = activeSession?.status === "connected";
  const runQuickCommand = (command: SshQuickCommand) => {
    if (!activeSession) return;
    // A command that is not auto-run is left in the prompt for editing.
    if (
      sendTerminalInput(
        activeSession.id,
        sshCommandInput(command),
        !command.auto_enter,
      )
    ) {
      setCommandsOpen(false);
    }
  };
  const submitCommandLine = () => {
    if (
      activeSession &&
      sendTerminalInput(activeSession.id, commandLineInput(commandText), false)
    ) {
      setCommandText("");
      return true;
    }
    return false;
  };
  const defaultTabTitle = (session: SshSession) => {
    const target = targetsQuery.data?.find(
      (item) => item.key === session.targetKey,
    );
    const index = sessions.findIndex((item) => item.id === session.id);
    return `${target?.name ?? t("终端")} ${index + 1}`;
  };
  const tabTitle = (session: SshSession) =>
    session.title || defaultTabTitle(session);
  const openRename = (session: SshSession) =>
    setRenaming({ sessionId: session.id, value: session.title ?? "" });
  const saveRename = async () => {
    if (!renaming) return;
    const session = sessions.find((item) => item.id === renaming.sessionId);
    if (!session) {
      setRenaming(null);
      return;
    }
    const title = renaming.value.trim().slice(0, MAX_TAB_TITLE);
    updateSession(session.id, (current) => ({
      ...current,
      title: title || undefined,
    }));
    if (session.serverSessionId) {
      setRenameSaving(true);
      try {
        const record = await renameSshSession(session.serverSessionId, title);
        updateSession(session.id, (current) => ({
          ...current,
          title: record.title ?? undefined,
        }));
        void sessionsQuery.refetch();
      } catch (error) {
        reportError(
          error instanceof Error ? error.message : t("重命名失败"),
          error,
        );
        return;
      } finally {
        setRenameSaving(false);
      }
    }
    setRenaming(null);
  };
  const toggleMobileTools = () => {
    const open = !mobileToolsOpen;
    setMobileToolsOpen(open);
    try {
      localStorage.setItem(sshMobileToolsStorageKey, open ? "1" : "0");
    } catch {
      // Only a convenience; the toggle still works for this visit.
    }
  };

  return (
    <div ref={pageRef} className="ssh-page">
      <div ref={workspaceRef} className="ssh-workspace">
        <Card className="ssh-terminal-card">
          <div className="ssh-mobile-terminal-header">
            <WorkspaceHome />
            <div className="ssh-mobile-terminal-title">
              <Typography.Text strong>
                {activeSession?.title || selectedTarget?.name || t("SSH 终端")}
              </Typography.Text>
              <Typography.Text type="secondary">
                {activeSession
                  ? statusLabel(activeSession.status)
                  : t("无会话")}
              </Typography.Text>
            </div>
            <Space size={2}>
              <RemoteFullscreenButton {...fullscreen} mobile />
              <Tooltip title={t("复制选中内容；未选择时复制全部终端内容")}>
                <Button
                  type="text"
                  icon={<CopyOutlined />}
                  aria-label={t("复制终端内容")}
                  onClick={() => {
                    if (!activeSession) return;
                    // Touch screens cannot select inside xterm; offer a
                    // native text box instead of copying everything blindly.
                    if (window.matchMedia?.("(pointer: coarse)").matches) {
                      openCopySheet(activeSession.id);
                    } else {
                      void copyTerminalContent(activeSession.id);
                    }
                  }}
                />
              </Tooltip>
              <PermissionButton
                type="text"
                icon={<PlusOutlined />}
                permission="system:ssh:connect"
                aria-label={t("新建终端")}
                onClick={() => createSession()}
              />
              <Button
                type="text"
                icon={<MoreOutlined />}
                aria-label={t("终端控制")}
                onClick={() => setMobileControlsOpen(true)}
              />
            </Space>
          </div>
          <div
            className={`ssh-window-bar${sessions.length === 1 ? " is-single" : ""}`}
          >
            <div
              className="ssh-tabstrip"
              role="tablist"
              aria-label={t("终端会话")}
            >
              {sessions.map((session) => {
                const active = session.id === activeSession?.id;
                return (
                  <div
                    key={session.id}
                    className={`ssh-tab${active ? " is-active" : ""}`}
                  >
                    <button
                      type="button"
                      role="tab"
                      aria-selected={active}
                      className="ssh-tab-main"
                      title={`${tabTitle(session)} · ${statusLabel(session.status)}${t("（双击重命名）")}`}
                      onClick={() => setActiveSessionId(session.id)}
                      onDoubleClick={() => openRename(session)}
                    >
                      <span
                        className={`ssh-status-dot is-${session.status}`}
                        aria-label={statusLabel(session.status)}
                      />
                      <span className="ssh-tab-title">{tabTitle(session)}</span>
                    </button>
                    {sessions.length > 1 && (
                      <button
                        type="button"
                        className="ssh-tab-close"
                        aria-label={t("关闭标签")}
                        onClick={() => closeSession(session.id)}
                      >
                        <CloseOutlined />
                      </button>
                    )}
                  </div>
                );
              })}
              <Tooltip title={t("新建终端")}>
                <PermissionButton
                  type="text"
                  size="small"
                  className="ssh-tab-add"
                  icon={<PlusOutlined />}
                  permission="system:ssh:connect"
                  aria-label={t("新建终端")}
                  onClick={() => createSession()}
                />
              </Tooltip>
            </div>
            {activeSession && (
              <div className="ssh-window-actions">
                <Select
                  size="small"
                  variant="borderless"
                  className="ssh-target-select"
                  popupMatchSelectWidth={false}
                  loading={targetsQuery.isFetching}
                  value={activeSession.targetKey}
                  options={targetOptions}
                  onChange={(value) => {
                    updateSession(activeSession.id, (current) => ({
                      ...current,
                      targetKey: value,
                    }));
                  }}
                />
                {activeConnected ? (
                  <Tooltip title={t("断开（会话保留在服务器）")}>
                    <Button
                      type="text"
                      size="small"
                      icon={<DisconnectOutlined />}
                      aria-label={t("断开")}
                      onClick={() => disconnectSession(activeSession.id)}
                    />
                  </Tooltip>
                ) : (
                  <Tooltip title={t("连接")}>
                    <PermissionButton
                      type="text"
                      size="small"
                      icon={<LinkOutlined />}
                      permission="system:ssh:connect"
                      aria-label={t("连接")}
                      loading={
                        ticketMutation.isPending ||
                        createSessionMutation.isPending
                      }
                      onClick={() => connectSession(activeSession.id)}
                    />
                  </Tooltip>
                )}
                <Tooltip title={t("粘贴")}>
                  <Button
                    type="text"
                    size="small"
                    icon={<SnippetsOutlined />}
                    aria-label={t("粘贴")}
                    disabled={!activeConnected}
                    onClick={() => void pasteIntoTerminal(activeSession.id)}
                  />
                </Tooltip>
                <Tooltip title={t("复制选中内容；未选择时复制全部")}>
                  <Button
                    type="text"
                    size="small"
                    icon={<CopyOutlined />}
                    aria-label={t("复制")}
                    onClick={() => copyTerminalContent(activeSession.id)}
                  />
                </Tooltip>
                <Tooltip title={t("清屏")}>
                  <Button
                    type="text"
                    size="small"
                    icon={<ClearOutlined />}
                    aria-label={t("清屏")}
                    onClick={() =>
                      runtimeMapRef.current
                        .get(activeSession.id)
                        ?.terminal.clear()
                    }
                  />
                </Tooltip>
                <Tooltip title={t("文件")}>
                  <Button
                    type="text"
                    size="small"
                    icon={<FolderOpenOutlined />}
                    aria-label={t("文件")}
                    disabled={!activeSession.serverSessionId}
                    onClick={() => openFileBrowser(activeSession)}
                  />
                </Tooltip>
                <Tooltip title={t("快捷命令")}>
                  <Button
                    type="text"
                    size="small"
                    icon={<ThunderboltOutlined />}
                    aria-label={t("快捷命令")}
                    onClick={() => setCommandsOpen(true)}
                  />
                </Tooltip>
                <Tooltip title={t("重命名标签")}>
                  <Button
                    type="text"
                    size="small"
                    icon={<EditOutlined />}
                    aria-label={t("重命名标签")}
                    onClick={() => openRename(activeSession)}
                  />
                </Tooltip>
                <RemoteFullscreenButton {...fullscreen} />
                <Tooltip title={t("刷新目标")}>
                  <Button
                    type="text"
                    size="small"
                    icon={<ReloadOutlined />}
                    aria-label={t("刷新目标")}
                    onClick={() => targetsQuery.refetch()}
                  />
                </Tooltip>
                <Popconfirm
                  title={t("关闭这个会话？")}
                  description={t("服务器上的终端进程会被结束")}
                  okText={t("关闭")}
                  cancelText={t("取消")}
                  onConfirm={() => void closeSharedSession(activeSession)}
                >
                  <Tooltip title={t("关闭会话")}>
                    <Button
                      type="text"
                      size="small"
                      danger
                      icon={<PoweroffOutlined />}
                      aria-label={t("关闭会话")}
                      loading={closeSessionMutation.isPending}
                    />
                  </Tooltip>
                </Popconfirm>
              </div>
            )}
          </div>
          {activeSession ? (
            <div
              className={`ssh-session-panel${mobileToolsOpen ? " is-mobile-tools-open" : ""}`}
            >
              {quickCommands.length > 0 && (
                <div className="ssh-quick-commands">
                  {quickCommands.map((command) => (
                    <Tooltip
                      key={command.id}
                      title={
                        <span className="ssh-quick-command-tip">
                          {command.command}
                        </span>
                      }
                    >
                      <Button
                        size="small"
                        disabled={!activeConnected}
                        onClick={() => runQuickCommand(command)}
                      >
                        {command.name}
                      </Button>
                    </Tooltip>
                  ))}
                  <Tooltip title={t("管理快捷命令")}>
                    <Button
                      size="small"
                      type="text"
                      icon={<ThunderboltOutlined />}
                      aria-label={t("管理快捷命令")}
                      onClick={() => setCommandsOpen(true)}
                    />
                  </Tooltip>
                </div>
              )}
              <div className="ssh-mobile-keybar">
                <Button
                  size="small"
                  icon={<SnippetsOutlined />}
                  onClick={() => void pasteIntoTerminal(activeSession.id)}
                >
                  {t("粘贴")}
                </Button>
                {specialKeys.map((key) => (
                  <Button
                    key={key.label}
                    size="small"
                    onClick={() =>
                      sendTerminalInput(activeSession.id, key.data)
                    }
                  >
                    {key.label}
                  </Button>
                ))}
              </div>
              <div className="ssh-terminal-stage" id={SSH_TERMINAL_STAGE_ID}>
                {sessions.map((session) => (
                  <SshTerminalHost
                    key={session.id}
                    sessionId={session.id}
                    active={activeSessionId === session.id}
                    onBind={bindHost}
                    onFocus={focusTerminal}
                  />
                ))}
                <TerminalScrollbar
                  key={activeSessionId}
                  getTerminal={getActiveTerminal}
                />
                {activeOverlay && (
                  <output
                    className={`ssh-status-overlay is-${activeOverlay.tone}`}
                  >
                    <div className="ssh-status-card">
                      <span className="ssh-status-icon" aria-hidden="true">
                        {activeOverlay.tone === "busy" ? (
                          <LoadingOutlined />
                        ) : activeOverlay.tone === "error" ? (
                          <ExclamationCircleOutlined />
                        ) : activeOverlay.tone === "warning" ? (
                          <DisconnectOutlined />
                        ) : activeSession.status === "closed" ? (
                          <PoweroffOutlined />
                        ) : (
                          <CodeOutlined />
                        )}
                      </span>
                      <strong>{activeOverlay.title}</strong>
                      <span className="ssh-status-description">
                        {activeOverlay.description}
                      </span>
                      {activeOverlay.action && (
                        <PermissionButton
                          type="primary"
                          permission="system:ssh:connect"
                          icon={
                            activeOverlay.action === "new" ? (
                              <PlusOutlined />
                            ) : (
                              <LinkOutlined />
                            )
                          }
                          onClick={() => {
                            reconnectAttemptsRef.current.delete(
                              activeSession.id,
                            );
                            void connectSession(activeSession.id);
                          }}
                        >
                          {activeOverlay.actionLabel}
                        </PermissionButton>
                      )}
                      {selectedTarget && (
                        <span className="ssh-status-target">
                          {selectedTarget.target_type === "local"
                            ? t("本机 Shell")
                            : `${selectedTarget.username}@${selectedTarget.host}`}
                        </span>
                      )}
                    </div>
                  </output>
                )}
              </div>
              <form
                className="ssh-command-bar"
                onSubmit={(event) => {
                  event.preventDefault();
                  submitCommandLine();
                }}
              >
                <Button
                  type="text"
                  className={`ssh-command-tools-toggle${mobileToolsOpen ? " is-active" : ""}`}
                  icon={<AppstoreOutlined />}
                  aria-label={
                    mobileToolsOpen
                      ? t("收起快捷键和快捷命令")
                      : t("展开快捷键和快捷命令")
                  }
                  aria-pressed={mobileToolsOpen}
                  onClick={toggleMobileTools}
                />
                <Input
                  value={commandText}
                  placeholder={
                    activeSession.status === "connected"
                      ? t("输入命令，回车发送")
                      : t("连接后可输入命令")
                  }
                  disabled={activeSession.status !== "connected"}
                  autoCapitalize="off"
                  autoCorrect="off"
                  autoComplete="off"
                  spellCheck={false}
                  enterKeyHint="send"
                  onChange={(event) => setCommandText(event.target.value)}
                  suffix={
                    <Button
                      type="text"
                      size="small"
                      className="ssh-command-expand"
                      icon={<FullscreenOutlined />}
                      aria-label={t("全屏编辑")}
                      disabled={activeSession.status !== "connected"}
                      onClick={() => setCommandEditorOpen(true)}
                    />
                  }
                />
                <Button
                  type="primary"
                  htmlType="submit"
                  icon={<SendOutlined />}
                  aria-label={t("发送命令")}
                  disabled={activeSession.status !== "connected"}
                />
              </form>
              <div className="ssh-statusbar">
                <span className="ssh-statusbar-item">
                  <CodeOutlined /> {targetLabel}
                </span>
                <span className="ssh-statusbar-item">
                  <span
                    className={`ssh-status-dot is-${activeSession.status}`}
                  />
                  {statusLabel(activeSession.status)}
                </span>
                <span className="ssh-statusbar-item ssh-statusbar-size">
                  {activeSession.terminalSize.cols} ×{" "}
                  {activeSession.terminalSize.rows}
                </span>
              </div>
            </div>
          ) : null}
        </Card>
      </div>
      <Modal
        title={t("重命名标签")}
        open={Boolean(renaming)}
        okText={t("保存")}
        cancelText={t("取消")}
        confirmLoading={renameSaving}
        onOk={() => void saveRename()}
        onCancel={() => setRenaming(null)}
        destroyOnHidden
      >
        <Input
          autoFocus
          value={renaming?.value ?? ""}
          maxLength={MAX_TAB_TITLE}
          showCount
          placeholder={
            renaming
              ? (() => {
                  const session = sessions.find(
                    (item) => item.id === renaming.sessionId,
                  );
                  return session ? defaultTabTitle(session) : "";
                })()
              : ""
          }
          onChange={(event) =>
            setRenaming((current) =>
              current ? { ...current, value: event.target.value } : current,
            )
          }
          onPressEnter={() => void saveRename()}
        />
        <Typography.Text type="secondary" className="ssh-rename-hint">
          {t(
            "留空则恢复默认名称；名称保存在服务器上，其他设备打开同一会话时也会显示",
          )}
        </Typography.Text>
      </Modal>
      <Drawer
        title={t("编辑命令")}
        open={commandEditorOpen}
        placement="bottom"
        height="100%"
        className="ssh-command-editor"
        onClose={() => setCommandEditorOpen(false)}
        extra={
          <Button
            type="primary"
            icon={<SendOutlined />}
            disabled={!activeConnected}
            onClick={() => {
              if (submitCommandLine()) {
                setCommandEditorOpen(false);
              }
            }}
          >
            {t("发送")}
          </Button>
        }
      >
        <Input.TextArea
          value={commandText}
          className="ssh-command-editor-input"
          placeholder={t("多行内容会逐行发送执行；留空发送相当于按回车")}
          autoFocus
          autoCapitalize="off"
          autoCorrect="off"
          autoComplete="off"
          spellCheck={false}
          onChange={(event) => setCommandText(event.target.value)}
        />
      </Drawer>
      <Drawer
        title={t("终端控制")}
        open={mobileControlsOpen}
        placement="bottom"
        height="auto"
        className="ssh-mobile-controls-drawer"
        onClose={() => setMobileControlsOpen(false)}
      >
        {activeSession ? (
          <Space direction="vertical" size={12} className="admin-full-width">
            <Select
              loading={targetsQuery.isFetching}
              value={activeSession.targetKey}
              className="admin-full-width"
              onChange={(value) => {
                updateSession(activeSession.id, (current) => ({
                  ...current,
                  targetKey: value,
                }));
              }}
              options={(targetsQuery.data ?? []).map((targetOption) => ({
                value: targetOption.key,
                label:
                  targetOption.target_type === "local"
                    ? targetOption.name
                    : `${targetOption.name} (${targetOption.username}@${targetOption.host}:${targetOption.port ?? 22})`,
              }))}
            />
            <div className="ssh-mobile-control-grid">
              <PermissionButton
                type="primary"
                icon={<LinkOutlined />}
                permission="system:ssh:connect"
                loading={
                  ticketMutation.isPending || createSessionMutation.isPending
                }
                onClick={() => {
                  setMobileControlsOpen(false);
                  connectSession(activeSession.id);
                }}
              >
                {t("连接")}
              </PermissionButton>
              <Button
                icon={<DisconnectOutlined />}
                onClick={() => {
                  setMobileControlsOpen(false);
                  disconnectSession(activeSession.id);
                }}
              >
                {t("断开")}
              </Button>
              <Button
                icon={<ClearOutlined />}
                onClick={() => {
                  runtimeMapRef.current.get(activeSession.id)?.terminal.clear();
                  setMobileControlsOpen(false);
                }}
              >
                {t("清屏")}
              </Button>
              <Button
                icon={<EditOutlined />}
                onClick={() => {
                  setMobileControlsOpen(false);
                  openRename(activeSession);
                }}
              >
                {t("重命名")}
              </Button>
              <Button
                icon={<CopyOutlined />}
                onClick={() => {
                  setMobileControlsOpen(false);
                  openCopySheet(activeSession.id);
                }}
              >
                {t("复制")}
              </Button>
              <Button
                icon={<FolderOpenOutlined />}
                disabled={!activeSession.serverSessionId}
                onClick={() => {
                  setMobileControlsOpen(false);
                  openFileBrowser(activeSession);
                }}
              >
                {t("文件")}
              </Button>
              <Button
                icon={<ThunderboltOutlined />}
                onClick={() => {
                  setMobileControlsOpen(false);
                  setCommandsOpen(true);
                }}
              >
                {t("快捷命令")}
              </Button>
              <Button
                icon={<ReloadOutlined />}
                onClick={() => targetsQuery.refetch()}
              >
                {t("刷新目标")}
              </Button>
              <Button
                danger
                icon={<CloseOutlined />}
                loading={closeSessionMutation.isPending}
                onClick={() => {
                  setMobileControlsOpen(false);
                  void closeSharedSession(activeSession);
                }}
              >
                {t("关闭会话")}
              </Button>
            </div>
          </Space>
        ) : null}
      </Drawer>
      <SshCommandsDrawer
        open={commandsOpen}
        commands={quickCommands}
        loading={quickCommandsQuery.isFetching}
        saving={saveQuickCommandsMutation.isPending}
        canRun={activeConnected}
        draftCommand={commandText}
        onClose={() => setCommandsOpen(false)}
        onSave={saveQuickCommands}
        onRun={runQuickCommand}
      />
      <Modal
        title={t("粘贴到终端")}
        open={pasteOpen}
        okText={t("发送")}
        cancelText={t("取消")}
        okButtonProps={{ disabled: !pasteText }}
        onCancel={() => setPasteOpen(false)}
        onOk={() => {
          if (activeSession && sendTerminalInput(activeSession.id, pasteText)) {
            setPasteOpen(false);
          }
        }}
        className="ssh-sheet-modal"
        destroyOnClose
      >
        <Typography.Paragraph type="secondary">
          {t(
            "长按下方输入框选择「粘贴」，确认内容后发送到终端（不会自动回车）。",
          )}
        </Typography.Paragraph>
        <Input.TextArea
          autoFocus
          value={pasteText}
          autoSize={{ minRows: 3, maxRows: 8 }}
          autoCapitalize="off"
          autoCorrect="off"
          spellCheck={false}
          onChange={(event) => setPasteText(event.target.value)}
        />
      </Modal>
      <Modal
        title={t("复制终端内容")}
        open={copySheetText !== null}
        footer={
          <Space>
            <Button onClick={() => setCopySheetText(null)}>{t("关闭")}</Button>
            <Button
              type="primary"
              icon={<CopyOutlined />}
              disabled={!copySheetText}
              onClick={async () => {
                try {
                  await writeClipboardText(copySheetText ?? "");
                  message.success(t("已复制"));
                  setCopySheetText(null);
                } catch (error) {
                  reportError(
                    error instanceof Error ? error.message : t("复制失败"),
                    error,
                  );
                }
              }}
            >
              {t("复制全部")}
            </Button>
          </Space>
        }
        onCancel={() => setCopySheetText(null)}
        className="ssh-sheet-modal"
      >
        <Typography.Paragraph type="secondary">
          {t("长按文字可以选择部分内容复制。")}
        </Typography.Paragraph>
        <Input.TextArea
          readOnly
          value={copySheetText ?? ""}
          autoSize={{ minRows: 6, maxRows: 14 }}
          className="ssh-copy-text"
        />
      </Modal>
      <Modal
        title={t("SSH 文件管理")}
        open={Boolean(fileBrowserSession)}
        width={900}
        footer={null}
        onCancel={() => {
          setFileBrowserSession(null);
          setFileBrowserPath(undefined);
        }}
        className="ssh-file-modal"
      >
        <Space direction="vertical" size={12} className="admin-full-width">
          <Space wrap className="ssh-file-toolbar">
            <Typography.Text type="secondary">{t("当前目录")}</Typography.Text>
            <Typography.Text code copyable>
              {sshFilesQuery.data?.path ?? fileBrowserPath ?? t("加载中...")}
            </Typography.Text>
            <Button
              size="small"
              disabled={!sshFilesQuery.data?.parent_path}
              onClick={() => {
                const parent = sshFilesQuery.data?.parent_path;
                if (parent) setFileBrowserPath(parent);
              }}
            >
              {t("上级目录")}
            </Button>
            <Button
              size="small"
              icon={<ReloadOutlined />}
              loading={sshFilesQuery.isFetching}
              onClick={() => sshFilesQuery.refetch()}
            >
              {t("刷新")}
            </Button>
          </Space>
          {sshFilesQuery.isError ? (
            <Empty
              description={
                sshFilesQuery.error instanceof Error
                  ? sshFilesQuery.error.message
                  : t("目录加载失败")
              }
            />
          ) : (
            <DataTable<SshFileRecord>
              rowKey="path"
              loading={sshFilesQuery.isFetching}
              columns={sshFileColumns}
              dataSource={[
                ...(sshFilesQuery.data?.directories ?? []),
                ...(sshFilesQuery.data?.files ?? []),
              ]}
              onRow={(record) => ({
                onDoubleClick: () =>
                  record.is_dir
                    ? setFileBrowserPath(record.path)
                    : void openFilePreview(record),
              })}
              pagination={false}
              scroll={{ x: 680, y: 460 }}
              className="ssh-file-table"
            />
          )}
        </Space>
      </Modal>
      <Modal
        title={filePreviewing?.name ?? t("文件预览")}
        open={Boolean(filePreviewing)}
        footer={null}
        width="min(980px, 96vw)"
        className="material-preview-modal ssh-file-preview-modal"
        onCancel={closeFilePreview}
      >
        <div className="material-preview-body">{renderFilePreview()}</div>
      </Modal>
    </div>
  );
}

import type { Segment, Turn } from "../../../api/admin/claurst";
import { t } from "../../../i18n";

export type DisplayMode = "chat" | "live" | "terminal" | "pipe";
export type Preferences = {
  cwd: string;
  provider?: string;
  model?: string;
  effort?: string;
  permission?: string;
  extras: Record<string, string | number | boolean | undefined>;
};
export type Usage = {
  input?: number;
  output?: number;
  cost?: number;
  turns?: number;
  model?: string;
};
export type Decision = {
  id: number | string;
  toolCall: { title: string; rawInput?: unknown };
  options: { optionId: string; name: string; kind: string }[];
};
export type Card = {
  role: "user" | "assistant" | "tool" | "notice" | "error" | "thinking";
  text: string;
  title?: string;
  key?: string;
  failed?: boolean;
  images?: string[];
};

const attachmentMarker = "[claurst-attachments] ";
export function attachmentPrompt(prompt: string, paths: string[]) {
  const question = prompt.trim() || t("请分析这些附件");
  if (!paths.length) return question;
  const header = attachmentMarker + t("工作目录中的附件（相对路径）");
  return [
    question,
    "",
    header,
    ...paths.map((path) => JSON.stringify(path)),
  ].join("\n");
}

// History and live replay contain the same relative paths that the model
// received. Only transform a complete, validated attachment block. Never
// treat ordinary conversation text or model output as a file to fetch.
export function workspaceAttachments(text: string) {
  const plain = { prompt: text, files: [] as { path: string; name: string }[] };
  const boundary = text.lastIndexOf("\n\n");
  if (boundary < 0 || !text.includes("claurst-attachments/")) return plain;
  const [heading, ...lines] = text.slice(boundary + 2).split("\n");
  if (
    !heading.startsWith(attachmentMarker) ||
    !lines.length ||
    lines.length > 12
  )
    return plain;
  const files = [];
  for (const line of lines) {
    try {
      const path: unknown = JSON.parse(line);
      if (typeof path !== "string") return plain;
      const match = /^claurst-attachments\/[a-f0-9]{32}-([^/\\\r\n]+)$/.exec(
        path,
      );
      if (!match) return plain;
      files.push({ path, name: match[1] });
    } catch {
      return plain;
    }
  }
  return { prompt: text.slice(0, boundary), files };
}

// Claurst separates tool names at the top level only. Preserve custom rules
// such as Bash(git status *) and MCP tool names when reopening settings.
export function toolRules(raw = "") {
  const rules: string[] = [];
  let current = "";
  let depth = 0;
  for (const char of raw) {
    if (char === "(") depth++;
    if (char === ")") depth = Math.max(0, depth - 1);
    if (depth === 0 && /[,\s]/.test(char)) {
      if (current) rules.push(current);
      current = "";
    } else current += char;
  }
  if (current) rules.push(current);
  return [...new Set(rules)];
}

export function argumentsFor(
  settings: Preferences,
  session?: string,
  resume = false,
) {
  const args: string[] = [];
  const entries: Preferences["extras"] = {
    provider: settings.provider,
    model: settings.model,
    "permission-mode": settings.permission,
    effort: settings.effort,
    ...settings.extras,
  };
  for (const [name, value] of Object.entries(entries)) {
    if (value == null || value === false || value === "") continue;
    if (resume && name === "json-schema") continue;
    if (name === "add-dir") {
      for (const line of String(value).split("\n").filter(Boolean))
        args.push("--add-dir", line);
    } else if (value === true) args.push(`--${name}`);
    else args.push(`--${name}`, String(value));
  }
  if (session) args.push(resume ? "--resume" : "--session-id", session);
  return args;
}

// Parse only argv. Quotes preserve spaces; there is no shell expansion and
// Windows paths keep their backslashes. JSON arrays support exact argv.
export function parseArgs(source: string): string[] {
  let raw = source.trim();
  if (raw.startsWith("[")) {
    const args: unknown = JSON.parse(raw);
    if (!Array.isArray(args) || args.some((s) => typeof s !== "string"))
      throw Error(t("请使用字符串参数数组"));
    return args;
  }
  raw = raw.replace(/^claurst(?:\.exe)?(?:\s+|$)/i, "");
  const args: string[] = [];
  let current = "";
  let quote = "";
  let started = false;
  for (let i = 0; i < raw.length; i++) {
    const c = raw[i];
    if (!quote && /\s/.test(c)) {
      if (started) args.push(current);
      current = "";
      started = false;
      continue;
    }
    started = true;
    if (quote === c) {
      quote = "";
      continue;
    }
    if (!quote && (c === "'" || c === '"')) {
      quote = c;
      continue;
    }
    if (c === "\\" && quote !== "'" && raw[i + 1] === '"') {
      current += raw[++i];
      continue;
    }
    current += c;
  }
  if (quote) throw Error(t("命令参数的引号未闭合"));
  if (started) args.push(current);
  return args;
}

export function jsonLines(onLine: (line: string) => void) {
  let pending = "";
  const decoder = new TextDecoder();
  return (bytes?: Uint8Array) => {
    pending += decoder.decode(bytes, { stream: bytes !== undefined });
    const parts = pending.split(/\r?\n/);
    pending = bytes === undefined ? "" : (parts.pop() ?? "");
    for (const line of parts) if (line.trim()) onLine(line);
  };
}

function describe(value: unknown): string {
  if (typeof value === "string") return value;
  if (Array.isArray(value))
    return value
      .map((item) => describe(item?.text ?? item?.content ?? item))
      .join("\n");
  return JSON.stringify(value, null, 2) ?? "";
}
export function turnCards(turn: Turn): Card[] {
  if (typeof turn.content === "string")
    return [{ role: turn.role, text: turn.content }];
  if (!Array.isArray(turn.content)) return [];
  return turn.content.map((s: Segment): Card => {
    if (s.type === "text") return { role: turn.role, text: s.text ?? "" };
    if (s.type === "thinking")
      return { role: "thinking", text: s.thinking ?? "" };
    if (s.type === "tool_use")
      return {
        role: "tool",
        title: s.name,
        key: s.id,
        text: describe(s.input),
      };
    if (s.type === "tool_result")
      return {
        role: "tool",
        title: t("工具结果"),
        text: describe(s.content),
        failed: s.is_error,
      };
    return { role: "notice", text: s.type };
  });
}

export type Event = {
  type: string;
  session_id?: string;
  model?: string;
  message?: Turn;
  attempt?: number;
  reason?: string;
  is_error?: boolean;
  error?: string;
  result?: string;
  structured_output?: unknown;
  total_cost_usd?: number;
  num_turns?: number;
  usage?: { input_tokens: number; output_tokens: number };
};
// Ordinary Markdown questions are suggestions, never tool approvals.
export function replyChoices(text: string) {
  // Parse only a trailing question and list outside Markdown code fences.
  const blocks = text.split(/^\s*(?:```|~~~)/m);
  if (blocks.length % 2 === 0) return [];
  const lines = (blocks.at(-1) ?? "").trim().split(/\r?\n/).slice(-12);
  const labels: string[] = [];
  for (const line of lines.reverse()) {
    const value = line.trim();
    if (!value) continue;
    const choice = value.match(
      /^(?:[-*]|\d{1,2}[.、)）]|[A-H][.、)）:：])\s*(.{1,120})$/,
    )?.[1];
    if (!choice) {
      return /[?？]/.test(value) && labels.length >= 2 && labels.length <= 8
        ? labels.reverse()
        : [];
    }
    const label = choice.replace(/^\*\*(.*?)\*\*$/, "$1").trim();
    if (!label || /^[!\/]/.test(label) || labels.includes(label)) return [];
    labels.push(label);
  }
  return [];
}

export function nextSteps(text: string) {
  if (!text.trim()) return [];
  const explicit = replyChoices(text);
  if (explicit.length) return explicit;
  if (/失败|异常|报错|错误|\berror\b|exception/i.test(text))
    return [t("帮我定位最可能的原因"), t("给出逐步排查清单")];
  if (text.includes("```")) return [t("解释关键代码"), t("补充测试和边界情况")];
  if (/方案|对比|选择|options|compare/i.test(text))
    return [t("对比优缺点"), t("推荐一种方案并说明理由")];
  return [t("用实例说明"), t("整理成行动清单")];
}

export function printEvent(event: Event): Card[] {
  if (event.message) return turnCards(event.message);
  if (event.type === "result") {
    if (event.is_error)
      return [
        { role: "error", text: event.error || event.result || t("执行失败") },
      ];
    if (event.structured_output != null)
      return [
        {
          role: "tool",
          title: "JSON",
          text: describe(event.structured_output),
        },
      ];
  }
  if (event.type === "compacted")
    return [{ role: "notice", text: t("对话上下文已压缩") }];
  if (event.type === "retry")
    return [
      {
        role: "notice",
        text: `${t("重试")} ${event.attempt} · ${event.reason ?? ""}`,
      },
    ];
  return [];
}

// The ACP server streams content and requests explicit tool decisions. Keep
// approval ids separate from outgoing request ids and preserve all options.
type Update = {
  sessionUpdate: string;
  content?: { text?: string } | unknown[];
  toolCallId?: string;
  status?: string;
  title?: string;
  rawInput?: unknown;
  rawOutput?: unknown;
};
export type Rpc = {
  id?: number | string;
  method?: string;
  params?: Decision & { update?: Update };
  result?: { sessionId?: string; stopReason?: string };
  error?: { message: string };
};
export function applyUpdate(rows: Card[], update: Update): Card[] {
  const kind = update.sessionUpdate;
  if (kind === "agent_message_chunk" || kind === "agent_thought_chunk") {
    const role = kind === "agent_message_chunk" ? "assistant" : "thinking";
    const chunk = Array.isArray(update.content)
      ? describe(update.content)
      : (update.content?.text ?? "");
    const last = rows.at(-1);
    if (last?.role === role)
      return [...rows.slice(0, -1), { ...last, text: last.text + chunk }];
    return [...rows, { role, text: chunk }];
  }
  if (kind === "tool_call" || kind === "tool_call_update") {
    const index = rows.findIndex(
      (r) => r.role === "tool" && r.key === update.toolCallId,
    );
    const old = rows[index];
    const card: Card = {
      role: "tool",
      key: update.toolCallId,
      title: update.title ?? old?.title ?? t("工具"),
      failed: update.status === "failed",
      text: [
        old?.text,
        describe(update.rawInput),
        describe(update.rawOutput ?? update.content),
      ]
        .filter(Boolean)
        .join("\n"),
    };
    if (index < 0) return [...rows, card];
    return rows.map((row, i) => (i === index ? card : row));
  }
  return rows;
}

export function createAcp(
  cwd: string,
  io: {
    send: (data: string) => void;
    change: (u: Update) => void;
    decide: (d: Decision) => void;
    done: (error?: string) => void;
  },
  managed = false,
) {
  let id = managed ? 3 : 2;
  let session = "";
  let pending: unknown[] = [];
  const send = (body: object) =>
    io.send(`${JSON.stringify({ jsonrpc: "2.0", ...body })}\n`);
  const prompt = (content: unknown[]) =>
    send({
      id: ++id,
      method: "session/prompt",
      params: { sessionId: session, prompt: content },
    });
  return {
    replayTurn(requestId: number) {
      id = Math.max(id, requestId);
    },
    start(content: unknown[]) {
      pending = content;
      send({
        id: 1,
        method: "initialize",
        params: {
          protocolVersion: 1,
          clientCapabilities: {},
          clientInfo: { name: "claurst-web", version: "1" },
        },
      });
    },
    prompt,
    cancel() {
      if (session)
        send({ method: "session/cancel", params: { sessionId: session } });
    },
    answer(request: Decision, optionId: string) {
      send({
        id: request.id,
        result: { outcome: { outcome: "selected", optionId } },
      });
    },
    receive(rpc: Rpc) {
      if (
        rpc.method === "session/request_permission" &&
        rpc.params &&
        rpc.id != null
      ) {
        io.decide({ ...rpc.params, id: rpc.id });
        return;
      }
      if (rpc.method === "session/update" && rpc.params?.update) {
        io.change(rpc.params.update);
        return;
      }
      if (rpc.method) return;
      if (rpc.error) {
        io.done(rpc.error.message);
        return;
      }
      if (rpc.id === 1 && !managed)
        send({ id: 2, method: "session/new", params: { cwd, mcpServers: [] } });
      else if (rpc.id === 2 && rpc.result?.sessionId) {
        session = rpc.result.sessionId;
        if (!managed) prompt(pending);
        pending = [];
      } else if (rpc.id === id) io.done();
    },
  };
}

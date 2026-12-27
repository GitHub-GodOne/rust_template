import { useEffect, useRef, useState } from "react";
import {
  type AccountUsage,
  type BackgroundRun,
  type Question,
  type Request,
  type Session,
  launch,
} from "../../../api/admin/claurst";
import { t } from "../../../i18n";
import { createClientId } from "../../../utils/clientId";
import type { TerminalHandle } from "./TerminalPane";
import {
  type Card,
  type Decision,
  type DisplayMode,
  type Event,
  type Preferences,
  type Rpc,
  type Usage,
  applyUpdate,
  argumentsFor,
  createAcp,
  jsonLines,
  parseArgs,
  printEvent,
  turnCards,
} from "./protocol";

export function useEngine(
  refresh: () => void,
  onUsage: (value: AccountUsage) => void,
) {
  const [questions, setQuestions] = useState<Question[]>([]);
  const [tools, setTools] = useState<string[]>([]);
  function answer(id: string, text: string) {
    action({ type: "answer", id, text });
    setQuestions((items) => items.filter((item) => item.id !== id));
    if (text) setRows((items) => [...items, { role: "user", text }]);
  }
  const [mode, setMode] = useState<DisplayMode>("chat");
  const [rows, setRows] = useState<Card[]>([]);
  const [busy, setBusy] = useState(false);
  const [active, setActive] = useState(false);
  const [reference, setReference] = useState("");
  const [error, setError] = useState("");
  const [title, setTitle] = useState("");
  const [usage, setUsage] = useState<Usage>({});
  const [requests, setRequests] = useState<Decision[]>([]);
  const [session, setSession] = useState("");
  const [consoleOut, setOut] = useState("");
  const [diagnostic, setDiagnostic] = useState("");
  const [code, setCode] = useState<number>();
  const socket = useRef<WebSocket>();
  const control = useRef<AbortController>();
  const terminal = useRef<TerminalHandle>(null);
  const live = useRef<ReturnType<typeof createAcp>>();
  const text = (value: string) => {
    if (socket.current?.readyState === 1)
      socket.current.send(new TextEncoder().encode(value));
  };
  const action = (value: object) => {
    if (socket.current?.readyState === 1)
      socket.current.send(JSON.stringify(value));
  };
  useEffect(() => () => control.current?.abort(), []);

  function release(background = false) {
    if (!background) action({ type: "stop" });
    if (socket.current?.readyState === 1) refresh();
    control.current?.abort(background ? "background" : undefined);
    socket.current = undefined;
    live.current = undefined;
    setActive(false);
    setBusy(false);
    setRequests([]);
    setQuestions([]);
  }

  const stop = () => release(false);
  const leave = () => release(mode === "chat" || mode === "live");

  function clear(next: DisplayMode, previous?: Session) {
    leave();
    setMode(next);
    setRows(previous?.messages.flatMap(turnCards) ?? []);
    setTitle(previous?.title || "");
    setSession(previous?.id || "");
    setUsage(
      previous ? { model: previous.model, cost: previous.total_cost } : {},
    );
    setReference("");
    setError("");
    setDiagnostic("");
    setCode(undefined);
    setOut("");
  }

  async function run(
    request: Request,
    next: DisplayMode,
    afterReady?: () => void,
  ) {
    leave();
    const abort = new AbortController();
    control.current = abort;
    setMode(next);
    setError("");
    setReference("");
    setDiagnostic("");
    setBusy(true);
    setActive(true);
    setCode(undefined);
    if (next === "pipe") setOut("");
    const decoder = new TextDecoder();
    let completed = false;
    let received = false;
    let hasResult = false;
    const line = jsonLines((raw) => {
      let obj: Event & Rpc;
      try {
        obj = JSON.parse(raw);
      } catch {
        setDiagnostic((d) => `${d + raw}\n`.slice(-24000));
        return;
      }
      if (next === "live") {
        live.current?.receive(obj);
        return;
      }
      const event: Event = obj;
      if (event.session_id) setSession(event.session_id);
      if (event.type === "system") setUsage({ model: event.model });
      if (event.type === "assistant") received = true;
      const cards = printEvent(event);
      if (event.type === "result") {
        hasResult = true;
        setUsage((prev) => ({
          ...prev,
          cost: event.total_cost_usd,
          turns: event.num_turns,
          input: event.usage?.input_tokens,
          output: event.usage?.output_tokens,
        }));
        if (!received && !event.is_error && event.result)
          cards.push({ role: "assistant", text: event.result });
      }
      if (cards.length) setRows((prev) => [...prev, ...cards]);
    });
    const end = () => {
      if (completed || abort.signal.aborted) return;
      completed = true;
      if (next === "chat" || next === "live") line();
      if (next === "pipe") setOut((s) => s + decoder.decode());
      setBusy(false);
      setActive(false);
      setRequests([]);
      setQuestions([]);
      live.current = undefined;
      refresh();
    };
    try {
      const connection = await launch(
        request,
        {
          bytes: (data) => {
            if (next === "terminal") terminal.current?.write(data);
            else if (next === "pipe") {
              const output = decoder.decode(data, { stream: true });
              setOut((value) => value + output);
            } else line(data);
          },
          control: (msg) => {
            if (msg.type === "restoring") {
              setRows([{ role: "user", text: msg.text || t("图片") }]);
              setTitle(msg.text?.slice(0, 46) ?? "");
              setSession(msg.session ?? "");
            }
            if (msg.type === "truncated")
              setDiagnostic(t("较早的输出已省略，可在会话历史中查看"));
            if (msg.type === "replaced") {
              end();
              setError(t("任务已在另一个页面接续"));
            }
            if (msg.type === "turn") {
              if (typeof msg.rpcId === "number") {
                live.current?.replayTurn(msg.rpcId);
                setBusy(true);
              }
              if (msg.text)
                setRows((prev) => [
                  ...prev,
                  { role: "user", text: msg.text ?? "" },
                ]);
            }
            if (msg.type === "decided")
              setRequests((prev) => prev.filter((r) => r.id !== msg.rpcId));
            if (msg.type === "usage" && msg.usage) {
              onUsage(msg.usage);
              setTools(msg.tools ?? []);
            }
            if (msg.type === "limit")
              setError(
                msg.error === "Claurst 用量校验失败"
                  ? t("Claurst 用量校验失败")
                  : t("今日 Claurst 任务额度已用完"),
              );
            if (msg.type === "question" && msg.id && msg.question) {
              const q = {
                id: msg.id,
                question: msg.question,
                options: msg.options,
              };
              setQuestions((items) => [...items, q]);
            }
            if (msg.type === "answered")
              setQuestions((items) => items.filter((q) => q.id !== msg.id));
            if (msg.reference) setReference(msg.reference);
            if (msg.type === "ready") {
              if (next === "terminal") {
                terminal.current?.focus();
                terminal.current?.fit();
              }
              if (next === "live") {
                live.current = createAcp(
                  request.cwd,
                  {
                    send: text,
                    change: (u) => setRows((list) => applyUpdate(list, u)),
                    decide: (d) => setRequests((all) => [...all, d]),
                    done: (reason) => {
                      setBusy(false);
                      setRequests([]);
                      setQuestions([]);
                      if (reason) setError(reason);
                    },
                  },
                  true,
                );
              }
              afterReady?.();
            }
            if (msg.type === "stderr")
              setDiagnostic((value) =>
                (value + (msg.text ?? "")).slice(-32000),
              );
            if (msg.type === "exit") {
              end();
              setCode(msg.code);
              if (msg.error) setError(msg.error);
              else if (msg.code && !hasResult)
                setError(t("进程已退出，退出码 {0}", msg.code));
            }
          },
          detached: refresh,
          closed: () => {
            if (!completed) {
              end();
              setError(t("连接已断开，请重新启动会话"));
            }
          },
        },
        abort.signal,
      );
      if (!abort.signal.aborted) socket.current = connection;
    } catch (e) {
      if (!abort.signal.aborted) {
        end();
        setError(e instanceof Error ? e.message : t("启动失败"));
      }
    }
  }

  function send(prompt: string, settings: Preferences, images: string[] = []) {
    if (busy || (!prompt.trim() && !images.length)) return;
    setRows((prev) => [...prev, { role: "user", text: prompt, images }]);
    setTitle((old) => old || prompt.trim().slice(0, 46));
    if (mode === "live") {
      const parts: object[] = [];
      for (const image of images)
        parts.push({
          type: "image",
          mimeType: image.slice(5, image.indexOf(";")),
          data: image.split(",")[1],
        });
      if (prompt) parts.push({ type: "text", text: prompt });
      if (live.current) {
        setBusy(true);
        setError("");
        live.current.prompt(parts);
      } else
        void run(
          {
            mode: "pipe",
            cwd: settings.cwd,
            args: ["acp"],
            live: {
              prompt: parts,
              permission: settings.permission,
              effort: settings.effort,
              model: settings.model,
              allowed: String(settings.extras["allowed-tools"] ?? ""),
              denied: String(settings.extras["disallowed-tools"] ?? ""),
            },
          },
          "live",
        );
    } else {
      const id = session || createClientId("web");
      setSession(id);
      void run(
        {
          mode: "chat",
          cwd: settings.cwd,
          args: argumentsFor(settings, id),
          input: prompt,
          images,
        },
        "chat",
      );
    }
  }

  function openConsole(settings: Preferences, raw?: string, pending?: string) {
    let args: string[];
    try {
      args =
        raw === undefined
          ? argumentsFor(settings, session, true)
          : parseArgs(raw);
    } catch (e) {
      setError(String(e));
      return;
    }
    // Ensure the terminal is mounted and fitted before starting ConPTY.
    setMode("terminal");
    window.requestAnimationFrame(() => {
      terminal.current?.reset();
      void run(
        {
          mode: "terminal",
          cwd: settings.cwd,
          args,
          cols: terminal.current?.cols() ?? 110,
          rows: terminal.current?.rows() ?? 30,
        },
        "terminal",
        () => {
          if (pending) terminal.current?.stage(pending);
        },
      );
    });
  }

  function pipe(
    settings: Preferences,
    raw: string,
    input: string,
    eof: boolean,
  ) {
    try {
      void run(
        { mode: "pipe", cwd: settings.cwd, args: parseArgs(raw), input, eof },
        "pipe",
      );
    } catch (e) {
      setError(String(e));
    }
  }

  function decide(d: Decision, choice: string) {
    live.current?.answer(d, choice);
    setRequests((all) => all.filter((other) => other.id !== d.id));
  }

  function resume(item: BackgroundRun) {
    setSession(item.session ?? "");
    setRows([]);
    setTitle(item.title);
    setUsage({});
    void run(
      {
        mode: item.mode === "live" ? "pipe" : "chat",
        args: [],
        cwd: item.cwd,
        resume: item.id,
      },
      item.mode,
    );
  }

  return {
    resume,
    mode,
    rows,
    busy,
    active,
    reference,
    error,
    setError,
    title,
    usage,
    session,
    consoleOut,
    diagnostic,
    code,
    requests,
    questions,
    answer,
    tools,
    terminal,
    clear,
    send,
    openConsole,
    pipe,
    text,
    action,
    stop,
    decide,
    cancel: () => {
      if (mode === "live" && live.current && busy) {
        live.current.cancel();
        setRequests([]);
      } else stop();
    },
  };
}

import { t } from "../i18n";

const storageKey = "gpt-images.diagnostics.v1";
export interface Diagnostic {
  traceId: string;
  time: string;
  code: string;
  service: string;
  status?: number;
  page: string;
}
export interface Notice extends Diagnostic {
  message: string;
}
export function requestId() {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6] & 15) | 64;
  bytes[8] = (bytes[8] & 63) | 128;
  const hex = Array.from(bytes, (byte) =>
    byte.toString(16).padStart(2, "0"),
  ).join("");
  return [
    hex.slice(0, 8),
    hex.slice(8, 12),
    hex.slice(12, 16),
    hex.slice(16, 20),
    hex.slice(20),
  ].join("-");
}
let history: Diagnostic[] = [];
try {
  const stored: unknown = JSON.parse(
    sessionStorage.getItem(storageKey) ?? "[]",
  );
  if (Array.isArray(stored))
    history = stored
      .filter(
        (v): v is Diagnostic =>
          typeof v?.traceId === "string" &&
          typeof v?.time === "string" &&
          typeof v?.service === "string" &&
          typeof v?.code === "string" &&
          typeof v?.page === "string",
      )
      .slice(0, 100);
} catch {
  /* Private browsing may have no storage. */
}
let queue: Notice[] = [];
let hints: string[] = [];
const listeners = new Set<() => void>();
let showingHistory = false;
function snapshot() {
  return { current: queue[0], hint: hints[0], history, showingHistory };
}
let state = snapshot();
function emit() {
  state = snapshot();
  for (const notify of listeners) notify();
}
export const diagnostics = {
  subscribe(notify: () => void) {
    listeners.add(notify);
    return () => {
      listeners.delete(notify);
    };
  },
  snapshot: () => state,
  history() {
    showingHistory = true;
    emit();
  },
  close() {
    if (showingHistory) showingHistory = false;
    else if (hints.length) hints = hints.slice(1);
    else queue = queue.slice(1);
    emit();
  },
};

export function recordFailure(
  message: string,
  data: Pick<Diagnostic, "code" | "service"> &
    Partial<Pick<Diagnostic, "traceId" | "status">>,
): Notice {
  const record: Diagnostic = {
    code: data.code,
    service: data.service.split(/[?#]/, 1)[0],
    status: data.status,
    traceId:
      data.traceId &&
      /^[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}$/i.test(data.traceId)
        ? data.traceId
        : requestId(),
    time: new Date().toISOString(),
    page: location.pathname,
  };
  history = [
    record,
    ...history.filter((r) => r.traceId !== record.traceId),
  ].slice(0, 100);
  try {
    sessionStorage.setItem(storageKey, JSON.stringify(history));
  } catch {
    /* Keep the in-memory history. */
  }
  emit();
  return { ...record, message };
}
type Reportable = { message?: string; diagnostic?: Notice; code?: string };
const shown = new WeakSet<object>();
/** Ant Design includes form values in its rejection. Only display the rule messages. */
export function reportFormValidation(input: unknown): boolean {
  if (
    !input ||
    typeof input !== "object" ||
    !("errorFields" in input) ||
    !Array.isArray(input.errorFields)
  )
    return false;
  if (shown.has(input) || ("outOfDate" in input && input.outOfDate))
    return true;
  shown.add(input);
  const messages = new Set<string>();
  for (const field of input.errorFields) {
    if (!Array.isArray(field?.errors)) continue;
    for (const message of field.errors) {
      if (typeof message === "string" && message.trim()) messages.add(message);
    }
  }
  showValidationHint([...messages].join("\n"));
  return true;
}

export function showValidationHint(hint: string) {
  if (hint && !hints.includes(hint)) {
    hints = [...hints, hint];
    emit();
  }
}

export function reportError(input: unknown, cause?: unknown) {
  const err = (cause ?? input) as Reportable | undefined;
  if (reportFormValidation(err)) return;
  if (err?.code === "REAUTH_CANCELLED" || err?.code === "ERR_CANCELED") return;
  if (err && typeof err === "object") {
    if (shown.has(err)) return;
    shown.add(err);
  }
  const message =
    typeof input === "string" ? input : err?.message || t("操作失败");
  const original = err?.diagnostic;
  const notice = original
    ? {
        ...original,
        message: message.includes(original.message)
          ? message
          : `${message} · ${original.message}`,
      }
    : recordFailure(message, { code: "WEB_CLIENT", service: t("浏览器") });
  // Background polling can fail repeatedly while a dialog is already visible.
  if (
    !queue.some(
      (n) =>
        n.code === notice.code &&
        n.service === notice.service &&
        n.page === notice.page &&
        n.message === notice.message,
    )
  ) {
    queue = [...queue, notice].slice(0, 20);
    emit();
  }
}

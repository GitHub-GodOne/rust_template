import { type ApiResponse, unwrap } from "../auth";
import { apiClient } from "../client";

export type Model = { id: string; name: string; provider_id: string };
export type Summary = {
  id: string;
  title: string | null;
  updated_at: string;
  working_dir: string | null;
  model: string;
  total_cost: number;
  total_tokens: number;
  tags: string[];
};
export type Segment = {
  type: string;
  text?: string;
  thinking?: string;
  id?: string;
  name?: string;
  input?: unknown;
  tool_use_id?: string;
  content?: unknown;
  is_error?: boolean;
};
export type Turn = { role: "user" | "assistant"; content: string | Segment[] };
export type Session = Summary & { messages: Turn[] };
export type Directory = { name: string; path: string; root_key: string };
export type AccountUsage = { used: number; limit: number | null };
export type WorkbenchConnection = ModelConnection & {
  model?: string;
  clear_key?: boolean;
};
export type Question = {
  id: string;
  question: string;
  options?: string[] | null;
};
export const permissionModes = [
  "default",
  "plan",
  "accept-edits",
  "bypass-permissions",
] as const;
export const effortLevels = [
  "low",
  "medium",
  "high",
  "xhigh",
  "max",
  "ultracode",
] as const;
export type RunDefaults = {
  permission: (typeof permissionModes)[number];
  effort: (typeof effortLevels)[number];
};
export type BackgroundRun = {
  id: string;
  mode: "chat" | "live";
  session?: string | null;
  title: string;
  cwd: string;
  waiting: boolean;
  done: boolean;
  connected: boolean;
};
export type Workspace = {
  runs?: BackgroundRun[];
  defaults?: RunDefaults;
  search_provider?: string;
  web_search?: boolean;
  web_read?: boolean;
  workbench?: WorkbenchConnection | null;
  tools: string[];
  usage: AccountUsage;
  cwd: string;
  directories: Directory[];
  sessions: Summary[];
};
export type ModelConnection = {
  provider: string;
  api_base: string;
  api_key?: string;
  saved_bot_key?: boolean;
  saved_workbench_key?: boolean;
};
export type Quotas = {
  daily_limit?: number | null;
  users: Record<string, number>;
};
export type NetworkSettings = {
  provider: "bing" | "duck_duck_go" | "baidu" | "searxng" | "brave" | "serply";
  search: boolean;
  read: boolean;
  group_search: boolean;
  group_read: boolean;
  trust_fake_ip: boolean;
  endpoint: string;
  api_key?: string;
  clear_key?: boolean;
};
export type ServerSettings = ModelConnection & {
  defaults?: RunDefaults;
  network?: NetworkSettings;
  workbench?: WorkbenchConnection | null;
  quota?: Quotas | null;
  model: string;
  enabled: boolean;
  directories: Directory[];
  clear_key?: boolean;
};
export type SettingsResponse = {
  settings: ServerSettings;
  has_key: boolean;
  has_workbench_key: boolean;
  has_search_key: boolean;
  usage: Record<string, number>;
};
const root = "/admin/claurst";
export async function workspace() {
  return unwrap(
    (await apiClient.get<ApiResponse<Workspace>>(`${root}/workspace`)).data,
  );
}
export async function models() {
  return unwrap(
    (
      await apiClient.get<ApiResponse<Model[]>>(`${root}/models`, {
        timeout: 35000,
      })
    ).data,
  );
}
export async function history(id: string) {
  return unwrap(
    (
      await apiClient.get<ApiResponse<Session>>(
        `${root}/sessions/${encodeURIComponent(id)}`,
      )
    ).data,
  );
}

export type Request = {
  resume?: string;
  mode: "chat" | "pipe" | "terminal";
  live?: {
    prompt?: unknown[];
    permission?: string;
    effort?: string;
    model?: string;
    allowed?: string;
    denied?: string;
  };
  args: string[];
  cwd: string;
  input?: string;
  images?: string[];
  eof?: boolean;
  cols?: number;
  rows?: number;
};
export type Control = {
  type:
    | "restoring"
    | "turn"
    | "decided"
    | "replaced"
    | "truncated"
    | "ready"
    | "exit"
    | "stderr"
    | "limit"
    | "usage"
    | "question"
    | "answered";
  rpcId?: number | string;
  session?: string;
  id?: string;
  question?: string;
  options?: string[] | null;
  tools?: string[];
  usage?: AccountUsage;
  code?: number;
  reference?: string;
  error?: string;
  text?: string;
};
export async function launch(
  request: Request,
  handlers: {
    bytes: (data: Uint8Array) => void;
    control: (message: Control) => void;
    closed: () => void;
    detached: () => void;
  },
  signal: AbortSignal,
) {
  const { ticket } = unwrap(
    (await apiClient.post<ApiResponse<{ ticket: string }>>(`${root}/tickets`))
      .data,
  );
  // Switching views while waiting for a ticket must not discard the
  // submitted turn. Send it once, then detach at the first server ack.
  const background = () =>
    signal.aborted && signal.reason === "background" && !request.resume;
  if (signal.aborted && !background()) return;
  const url = new URL(`/api${root}/ws`, window.location.href);
  url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
  const ws = new WebSocket(url, ["claurst-v1", `ticket.${ticket}`]);
  ws.binaryType = "arraybuffer";
  let submitted = false;
  const abort = () => {
    if (background() && !submitted) return;
    ws.close();
  };
  signal.addEventListener("abort", abort, { once: true });
  ws.onopen = () => {
    if (!signal.aborted || background()) {
      ws.send(JSON.stringify(request));
      submitted = true;
    }
  };
  ws.onmessage = ({ data }) => {
    if (signal.aborted) {
      ws.close();
      return;
    }
    if (typeof data === "string") handlers.control(JSON.parse(data));
    else handlers.bytes(new Uint8Array(data));
  };
  ws.onclose = () => {
    signal.removeEventListener("abort", abort);
    if (!signal.aborted) handlers.closed();
    else if (background()) handlers.detached();
  };
  return ws;
}

export async function selectWorkspace(cwd: string) {
  return unwrap(
    (
      await apiClient.put<ApiResponse<{ cwd: string }>>(`${root}/workspace`, {
        cwd,
      })
    ).data,
  );
}
export async function getClaurstSettings() {
  return unwrap(
    (await apiClient.get<ApiResponse<SettingsResponse>>(`${root}/settings`))
      .data,
  );
}
export async function saveClaurstSettings(input: ServerSettings) {
  return unwrap(
    (
      await apiClient.put<ApiResponse<SettingsResponse>>(
        `${root}/settings`,
        input,
      )
    ).data,
  );
}
export async function discoverModels(
  input: ModelConnection,
  signal: AbortSignal,
) {
  return unwrap(
    (
      await apiClient.post<ApiResponse<Model[]>>(`${root}/models`, input, {
        signal,
        timeout: 30000,
      })
    ).data,
  );
}

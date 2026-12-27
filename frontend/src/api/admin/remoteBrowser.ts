import { type ApiResponse, unwrap } from "../auth";
import { apiClient } from "../client";

export interface BrowserStatus {
  available: boolean;
  browser: string | null;
  platform: string;
  reason: "invalid_path" | "installing" | "missing" | null;
  architecture: string;
  install_package: string | null;
  installing: boolean;
  display_ready: boolean;
  can_install_display: boolean;
  install_error: string | null;
}

const root = "/admin/remote-browser";

export async function getBrowserStatus() {
  return unwrap(
    (await apiClient.get<ApiResponse<BrowserStatus>>(`${root}/status`)).data,
  );
}

export async function installBrowser() {
  return unwrap(
    (await apiClient.post<ApiResponse<BrowserStatus>>(`${root}/install`)).data,
  );
}

export interface BrowserSettings {
  cdp: boolean;
  proxy: string | null;
  restore: boolean;
  clear_on_disconnect: boolean;
}

export interface BrowserInstance {
  id: string;
  status: "starting" | "connected" | "detached" | "closing" | "saved";
  last_active_at: string;
  tabs: number;
}
export type BrowserWorkspace = {
  settings: BrowserSettings;
  instances: BrowserInstance[];
};

export async function getWorkspace() {
  return unwrap(
    (await apiClient.get<ApiResponse<BrowserWorkspace>>(`${root}/workspace`))
      .data,
  );
}

export async function saveBrowserSettings(settings: BrowserSettings) {
  return unwrap(
    (
      await apiClient.put<ApiResponse<BrowserSettings>>(
        `${root}/settings`,
        settings,
      )
    ).data,
  );
}

export async function closeBrowser({
  id,
  erase,
}: { id: string; erase: boolean }) {
  const path = `${root}/instances/${encodeURIComponent(id)}`;
  if (erase) await apiClient.delete(path);
  else await apiClient.post(`${path}/close`);
}

export async function browserTicket(instance?: string) {
  return unwrap(
    (
      await apiClient.post<ApiResponse<{ ticket: string; expires_at: string }>>(
        `${root}/tickets`,
        null,
        { params: { instance_id: instance } },
      )
    ).data,
  );
}

export function openBrowserSocket(ticket: string) {
  const url = new URL(`/api${root}/ws`, location.href);
  url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
  return new WebSocket(url, ["remote-browser-v1", `ticket.${ticket}`]);
}

export type NetworkReport = {
  proxied: boolean;
  checked_at: string;
  checks: {
    host: string;
    elapsed_ms: number;
    http_status: number | null;
    result: "http" | "dns" | "tls" | "timeout" | "connect" | "proxy";
  }[];
};

export async function diagnoseNetwork() {
  return unwrap(
    (
      await apiClient.post<ApiResponse<NetworkReport>>(
        `${root}/diagnostics`,
        null,
        { timeout: 15000 },
      )
    ).data,
  );
}

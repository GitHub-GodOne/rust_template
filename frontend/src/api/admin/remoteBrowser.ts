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

export async function browserTicket() {
  return unwrap(
    (
      await apiClient.post<ApiResponse<{ ticket: string; expires_at: string }>>(
        `${root}/tickets`,
      )
    ).data,
  );
}

export function openBrowserSocket(ticket: string) {
  const url = new URL(`/api${root}/ws`, location.href);
  url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
  return new WebSocket(url, ["remote-browser-v1", `ticket.${ticket}`]);
}

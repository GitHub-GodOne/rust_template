import type {
  PublicRadioStation,
  RemoteAudioQuality,
  RemoteAudioQualityKey,
} from "./admin/remoteAudio";
import { type ApiResponse, unwrap } from "./auth";
import { locale, t } from "../i18n";

export type PublicRemoteAudioPage = {
  title: string;
  subtitle: string;
  requires_password: boolean;
  supported: boolean;
  message?: string | null;
  qualities: RemoteAudioQuality[];
  default_quality: RemoteAudioQualityKey;
  stations?: PublicRadioStation[];
};

const BASE = "/api/public/remote-audio";

export function parsePublicRadioUrl(raw: string) {
  try {
    const url = new URL(raw);
    const match = /^\/radio\/([a-z0-9][a-z0-9_-]{1,63})\/?$/i.exec(url.pathname);
    if (!match || !["http:", "https:"].includes(url.protocol) || url.username || url.password || url.search || url.hash) return;
    return { origin: url.origin, slug: match[1].toLowerCase() };
  } catch {
    return;
  }
}

async function publicRequest<T>(origin: string, path: string, body?: object) {
  const abort = new AbortController();
  const timer = window.setTimeout(() => abort.abort(), 15_000);
  try {
    const response = await fetch(`${origin}${BASE}${path}`, {
      credentials: "omit",
      redirect: "error",
      cache: "no-store",
      signal: abort.signal,
      headers: { "Accept-Language": locale, ...(body && { "Content-Type": "application/json" }) },
      ...(body && { method: "POST", body: JSON.stringify(body) }),
    }).catch(() => { throw new Error(t("无法连接所选电台")); });
    const envelope: ApiResponse<T> = await response.json().catch(() => {
      throw new Error(t("无法连接所选电台"));
    });
    return unwrap(envelope);
  } finally {
    window.clearTimeout(timer);
  }
}

export async function fetchPublicRemoteAudioPage(slug: string, origin = "") {
  const page = await publicRequest<PublicRemoteAudioPage>(origin, `/${encodeURIComponent(slug)}`);
  if (typeof page.title !== "string" || typeof page.subtitle !== "string" ||
      typeof page.requires_password !== "boolean" || typeof page.supported !== "boolean" ||
      (page.message != null && typeof page.message !== "string") ||
      !Array.isArray(page.qualities) || !["low", "standard", "high"].includes(page.default_quality)) {
    throw new Error(t("无法连接所选电台"));
  }
  return page;
}

export async function createPublicRemoteAudioTicket(
  slug: string,
  quality: RemoteAudioQualityKey,
  password: string,
  origin = "",
) {
  return publicRequest<{ ticket: string; expires_at: string }>(origin,
    `/${encodeURIComponent(slug)}/tickets`, { quality, password });
}

export function buildPublicRemoteAudioWebSocketUrl(ticket: string, origin = "") {
  const url = new URL(`${BASE}/ws/${encodeURIComponent(ticket)}`, origin || window.location.origin);
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  return url.href;
}

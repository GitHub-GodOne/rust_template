import type { SpaceKind, SpacePermissions } from "../../api/admin/publicSpaces";
import { t } from "../../i18n";

export type SpaceInfo = {
  id: number;
  name: string;
  kind: SpaceKind;
  permissions: SpacePermissions;
  protected: boolean;
  max_message_chars: number;
  viewer: { id: number; name: string } | null;
};
export type Joined = SpaceInfo & { viewer: NonNullable<SpaceInfo["viewer"]> };
export class GuestError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

// Never attach the administration bearer token or start the admin reauth flow.
export async function guestRequest<T>(
  path: string,
  body?: object,
  signal?: AbortSignal,
): Promise<T> {
  const multipart = typeof FormData !== "undefined" && body instanceof FormData;
  const res = await fetch(path, {
    signal,
    cache: "no-store",
    credentials: "same-origin",
    redirect: "error",
    ...(body
      ? {
          method: "POST",
          headers: multipart
            ? { "X-Public-Space": "1" }
            : { "Content-Type": "application/json" },
          body: multipart ? body : JSON.stringify(body),
        }
      : {}),
  });
  const result = await res.json().catch(() => null);
  if (!res.ok || !result?.success)
    throw new GuestError(
      res.status,
      result?.message ||
        (res.status === 413 ? t("文件过大") : t("无法访问此入口")),
    );
  return result.data;
}
export function guestUpload<T>(path: string, file: File) {
  const form = new FormData();
  form.append("file", file);
  return guestRequest<T>(path, form);
}
export function describeError(error: unknown) {
  return error instanceof GuestError
    ? error.message
    : t("网络连接失败，请重试");
}
export type GuestActions = {
  space: Joined;
  url: string;
  onError: (err: unknown) => void;
};

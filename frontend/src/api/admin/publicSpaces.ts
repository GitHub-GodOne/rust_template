import { type ApiResponse, unwrap } from "../auth";
import { apiClient } from "../client";

export type SpaceKind = "chat" | "library" | "files";
export type SpacePermissions = Partial<
  Record<
    | "upload"
    | "auto_publish"
    | "create"
    | "rename"
    | "edit"
    | "delete"
    | "chat_images"
    | "chat_files",
    boolean
  >
>;
export type SpaceConfig = {
  permissions: SpacePermissions;
  kind: SpaceKind;
  name: string;
  slug: string;
  enabled: boolean;
  on_main: boolean;
  port: number | null;
  target: string;
  include_private: boolean;
};
export type PublicSpace = SpaceConfig & {
  id: number;
  protected: boolean;
  listening: boolean;
};
export type SaveSpace = SpaceConfig & {
  password?: string;
  clear_password: boolean;
};
const path = "/admin/public-spaces";
export type ShareTarget = { kind: SpaceKind; value: string; label: string };
export async function fetchShareTargets() {
  return unwrap(
    (await apiClient.get<ApiResponse<ShareTarget[]>>(`${path}/targets`)).data,
  );
}
export async function fetchPublicSpaces() {
  return unwrap((await apiClient.get<ApiResponse<PublicSpace[]>>(path)).data);
}
export async function saveSpace(payload: SaveSpace, id?: number) {
  const res = id
    ? await apiClient.put<ApiResponse<SpaceConfig>>(`${path}/${id}`, payload)
    : await apiClient.post<ApiResponse<SpaceConfig>>(path, payload);
  return unwrap(res.data);
}
export async function removeSpace(id: number) {
  return unwrap(
    (await apiClient.delete<ApiResponse<object>>(`${path}/${id}`)).data,
  );
}

export function publicLinks(space: SpaceConfig) {
  const links: string[] = [];
  if (space.on_main)
    links.push(`${window.location.origin}/public/share/${space.slug}`);
  if (space.port)
    links.push(`http://${window.location.hostname}:${space.port}/`);
  return links;
}

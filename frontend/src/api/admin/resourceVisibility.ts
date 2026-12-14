import { type ApiResponse, unwrap } from "../auth";
import { apiClient } from "../client";

export type VisibilityResource =
  | "commands"
  | "command_history"
  | "scheduled_tasks"
  | "project_cli"
  | "chat_templates";
export type VisibilityScope = "owner" | "department" | "tenant" | "role";
type Grants = Record<VisibilityResource, VisibilityScope>;

export async function fetchVisibility(role: number) {
  const result = await apiClient.get<ApiResponse<Grants>>(
    `/admin/roles/${role}/resource-visibility`,
  );
  return unwrap(result.data);
}
export async function setVisibility({
  role,
  resource,
  scope,
}: { role: number; resource: VisibilityResource; scope: VisibilityScope }) {
  await apiClient.put(`/admin/roles/${role}/resource-visibility`, {
    resource,
    scope,
  });
}

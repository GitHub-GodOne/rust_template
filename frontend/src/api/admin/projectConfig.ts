import { type ApiResponse, unwrap } from "../auth";
import { apiClient } from "../client";

export type ConfigFields = Record<string, string | number | boolean>;
export type ProjectConfig = {
  file: string;
  revision: string;
  values: ConfigFields;
  pending: string[];
  templated: string[];
  can_restore: boolean;
};
export type ConfigAction = "save" | "restore" | "restart" | "save_and_restart";
const endpoint = "/admin/project-config";

export async function getProjectConfig() {
  return unwrap(
    (await apiClient.get<ApiResponse<ProjectConfig>>(endpoint)).data,
  );
}

export async function changeProjectConfig(change: {
  revision: string;
  action: ConfigAction;
  changes: ConfigFields;
}) {
  return unwrap(
    (await apiClient.post<ApiResponse<ProjectConfig>>(endpoint, change)).data,
  );
}

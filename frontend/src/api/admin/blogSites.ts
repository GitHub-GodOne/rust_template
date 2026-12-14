import { type ApiResponse, unwrap } from "../auth";
import { apiClient } from "../client";

export type SiteSettings = {
  name: string;
  binding: string;
  port: number;
  public_url?: string | null;
  enabled: boolean;
};

export type BlogSite = SiteSettings & {
  id: number;
  theme: string;
  running: boolean | null;
  inherited: boolean;
  error: string | null;
};

const endpoint = "/admin/blog-sites";
export async function listBlogSites() {
  return unwrap((await apiClient.get<ApiResponse<BlogSite[]>>(endpoint)).data);
}
export async function saveBlogSite({
  id,
  values,
}: { id?: number; values: SiteSettings }) {
  const response = id
    ? await apiClient.put<ApiResponse<BlogSite>>(`${endpoint}/${id}`, values)
    : await apiClient.post<ApiResponse<BlogSite>>(endpoint, values);
  return unwrap(response.data);
}
export async function removeBlogSite(id: number) {
  await apiClient.delete(`${endpoint}/${id}`);
}

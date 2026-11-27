import { type ApiResponse, unwrap } from "../auth";
import { apiClient } from "../client";
import type { PageResponse } from "./users";

export type RadioMaterial = { id: number; name: string };
export type RadioMaterialItem = RadioMaterial & {
  size_bytes: number;
  updated_at: string;
};
export type RadioMaterialLocation = {
  id: number;
  name: string;
  profile_id: number;
  profile_name: string;
};
export type MusicTrack = RadioMaterial & { duration_ms: number };
export type MusicStation = {
  slug: string;
  title: string;
  enabled: boolean;
  has_password: boolean;
  tracks: MusicTrack[];
};
export type MusicStationDraft = Omit<MusicStation, "has_password"> & {
  password?: string;
  clear_password?: boolean;
};

const base = "/admin/remote-audio/music";

export async function fetchMusicStations() {
  return unwrap((await apiClient.get<ApiResponse<MusicStation[]>>(base)).data);
}

export async function fetchMusicMaterialLocations() {
  return unwrap(
    (
      await apiClient.get<ApiResponse<RadioMaterialLocation[]>>(
        `${base}-materials/locations`,
      )
    ).data,
  );
}

export async function fetchMusicMaterials(
  keyword: string,
  page: number,
  bucketId: number,
  prefix: string,
) {
  return unwrap(
    (
      await apiClient.get<ApiResponse<PageResponse<RadioMaterialItem>>>(
        `${base}-materials`,
        {
          params: {
            keyword,
            page,
            page_size: 24,
            storage_bucket_id: bucketId,
            prefix,
            exact_prefix: !keyword,
          },
        },
      )
    ).data,
  );
}

export async function saveMusicStation(
  draft: MusicStationDraft,
  slug?: string,
) {
  const response = slug
    ? await apiClient.put<ApiResponse<MusicStation>>(
        `${base}/${encodeURIComponent(slug)}`,
        draft,
      )
    : await apiClient.post<ApiResponse<MusicStation>>(base, draft);
  return unwrap(response.data);
}

export async function deleteMusicStation(slug: string) {
  await apiClient.delete(`${base}/${encodeURIComponent(slug)}`);
}

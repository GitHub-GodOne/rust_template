import { useQuery } from "@tanstack/react-query";
import { fetchPreference } from "../api/preferences";
import { useAuthStore } from "../stores/auth";

export const fullscreenKey = "mobile_fullscreen";
export type FullscreenOptions = Record<string, boolean>;
const defaults = new Set(
  [
    "uploads",
    "files",
    "vnc",
    "rdp",
    "ssh",
    "im",
    "claurst",
    "remote-browser",
  ].map((name) => `/admin/system/${name}`),
);

export function fullscreenPath(path: string) {
  if (path.startsWith("/admin/system/content/articles/"))
    return "/admin/system/content";
  return path === "/admin" ? "/admin/dashboard" : path.replace(/\/$/, "");
}

export function fullscreenEnabled(path: string, options?: FullscreenOptions) {
  const key = fullscreenPath(path);
  return options?.[key] ?? defaults.has(key);
}

export function useMobileFullscreen() {
  const user = useAuthStore((s) => s.user?.pid);
  const queryKey = [fullscreenKey, user];
  const query = useQuery({
    queryKey,
    enabled: !!user,
    staleTime: 60000,
    queryFn: async () =>
      (await fetchPreference<FullscreenOptions>(fullscreenKey)).value ?? {},
  });
  return { query, queryKey };
}

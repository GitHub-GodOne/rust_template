import { useQuery } from "@tanstack/react-query";
import { workspace } from "../../../api/admin/claurst";
import { fetchPreference } from "../../../api/preferences";
import type { Preferences } from "./protocol";

export type ModelChoice = {
  model: string;
  provider?: string;
  connection: string;
};
export function useWorkbenchSettings(pid?: string, visible = true) {
  const query = useQuery({
    queryKey: ["claurst", pid, "sessions"],
    queryFn: workspace,
    staleTime: 0,
    enabled: !!pid && visible,
    refetchInterval: (state) =>
      state.state.data?.runs?.some((r) => !r.connected && !r.done)
        ? 5000
        : state.state.data?.runs?.length
          ? 15000
          : false,
  });
  const options = useQuery({
    queryKey: ["claurst", pid, "options"],
    enabled: !!pid,
    queryFn: async () =>
      (await fetchPreference<Preferences["extras"]>("claurst_options")).value ??
      {},
  });
  const model = useQuery({
    queryKey: ["claurst", pid, "model"],
    enabled: !!pid,
    queryFn: async () =>
      (await fetchPreference<ModelChoice>("claurst_model")).value,
  });
  return { query, options, model };
}

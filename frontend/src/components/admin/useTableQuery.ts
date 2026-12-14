import { useQuery, type UseQueryOptions } from "@tanstack/react-query";
import {
  collectTablePages,
  type TablePage,
  type TablePageSource,
} from "./tablePages";

/** All three views use the same authorized endpoint. Fixed scope is preserved even for the unfiltered export. */
export function useTableQuery<
  P extends { page?: number; page_size?: number },
  R extends TablePage<object>,
>(
  key: readonly unknown[],
  fetchPage: (params: P) => Promise<R>,
  params: P,
  options: Pick<UseQueryOptions<R>, "enabled" | "refetchInterval"> = {},
  fixedKeys: readonly (keyof P)[] = [],
) {
  const filters: Partial<P> = { ...params };
  delete filters.page;
  delete filters.page_size;
  const fixed: Partial<P> = {};
  for (const name of fixedKeys) {
    fixed[name] = params[name];
    delete filters[name];
  }
  const query = useQuery({
    ...options,
    queryKey: [...key, params],
    queryFn: () => fetchPage(params),
  });
  const pageSource: TablePageSource<R["items"][number]> = {
    key: [...key, "table-rows", filters, fixed],
    filtered: Object.values(filters).some(
      (value) => value != null && value !== "",
    ),
    load: (all, signal) =>
      collectTablePages<R["items"][number]>(
        (page, page_size) =>
          fetchPage({
            ...(all ? {} : filters),
            ...fixed,
            page,
            page_size,
          } as P) as Promise<TablePage<R["items"][number]>>,
        signal,
      ),
  };
  return { ...query, pageSource };
}

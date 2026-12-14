import { t } from "../../i18n";

export interface TablePage<T> {
  items: T[];
  page: number;
  page_size: number;
  total: number;
}

export interface TablePageSource<T> {
  key: readonly unknown[];
  load: (all: boolean, signal?: AbortSignal) => Promise<T[]>;
  filtered: boolean;
}

/** Honor the page size actually accepted by the endpoint. Never export a truncated result. */
export async function collectTablePages<T>(
  read: (page: number, size: number) => Promise<TablePage<T>>,
  signal?: AbortSignal,
): Promise<T[]> {
  signal?.throwIfAborted();
  const first = await read(1, 100);
  const size = first.page_size;
  const pages = Math.max(1, Math.ceil(first.total / size));
  const append = (result: TablePage<T>, page: number) => {
    signal?.throwIfAborted();
    if (
      result.page !== page ||
      size < 1 ||
      result.page_size !== size ||
      result.total !== first.total ||
      result.items.length !== Math.min(size, first.total - (page - 1) * size)
    ) {
      throw new Error(t("查询结果已变化，请刷新后重试"));
    }
    rows.push(...result.items);
  };
  const rows: T[] = [];
  append(first, 1);
  for (let page = 2; page <= pages; page += 3) {
    signal?.throwIfAborted();
    const batch = Array.from(
      { length: Math.min(3, pages - page + 1) },
      (_, i) => read(page + i, size),
    );
    (await Promise.all(batch)).forEach((result, i) => append(result, page + i));
  }
  return rows;
}

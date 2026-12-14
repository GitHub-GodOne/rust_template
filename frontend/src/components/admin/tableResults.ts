import type {
  ColumnsType,
  FilterValue,
  SorterResult,
} from "antd/es/table/interface";

export function selectTableRows<T extends object>(
  records: readonly T[],
  columns: ColumnsType<T>,
  filters: Record<string, FilterValue | null>,
  sorter?: SorterResult<T> | SorterResult<T>[],
) {
  let rows = records;
  for (const column of columns) {
    if (!("onFilter" in column) || !column.onFilter) continue;
    const values = filters[String(column.key)];
    const matches = column.onFilter;
    if (values?.length)
      rows = rows.filter((row) => values.some((value) => matches(value, row)));
  }
  const order = (Array.isArray(sorter) ? sorter : [sorter]).filter(
    (sort) => sort?.order,
  );
  if (!order.length) return rows;
  return [...rows].sort((a, b) => {
    for (const sort of order) {
      const sorter = sort?.column?.sorter;
      const compare =
        typeof sorter === "function"
          ? sorter
          : typeof sorter === "object"
            ? sorter.compare
            : undefined;
      if (sort && compare) {
        const result = compare(a, b, sort.order);
        if (result) return sort.order === "descend" ? -result : result;
      }
    }
    return 0;
  });
}

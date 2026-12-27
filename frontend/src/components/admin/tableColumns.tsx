import { Input, type TableColumnType } from "antd";
import type { ColumnsType } from "antd/es/table";
import { t } from "../../i18n";

export function columnKey<T>(column: ColumnsType<T>[number], index: number) {
  return String(
    column.key ??
      ("dataIndex" in column ? JSON.stringify(column.dataIndex) : undefined) ??
      index,
  );
}

export function readValue<T>(record: T, path: TableColumnType<T>["dataIndex"]) {
  let value: unknown = record;
  for (const field of Array.isArray(path) ? path : [path]) {
    if (value === null || typeof value !== "object") return undefined;
    value = Reflect.get(value, String(field));
  }
  return value;
}

const collator = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: "base",
});

function compareValues(left: unknown, right: unknown): number {
  if (left == null || right == null)
    return Number(left != null) - Number(right != null);
  if (typeof left === "number" && typeof right === "number")
    return left - right;
  if (typeof left === "boolean" && typeof right === "boolean")
    return Number(left) - Number(right);
  return collator.compare(String(left), String(right));
}

export function configureColumns<T extends object>(
  columns: ColumnsType<T>,
  hidden: string[],
  widths: Record<string, number>,
  local: boolean,
): ColumnsType<T> {
  return columns.flatMap((column, index): ColumnsType<T> => {
    const key = columnKey(column, index);
    if (hidden.includes(key)) return [];
    if ("children" in column) return [column];
    const action = column.title === t("操作") || column.key === "actions";
    const { dataIndex, title } = column;
    const configured = {
      ...column,
      key,
      className: [column.className, "exportable-column"]
        .filter(Boolean)
        .join(" "),
    };
    if (dataIndex !== undefined && !action && typeof title === "string") {
      configured.sorter ??= (a, b) =>
        compareValues(readValue(a, dataIndex), readValue(b, dataIndex));
      if (
        local &&
        !column.filters &&
        !column.filterDropdown &&
        !column.onFilter
      ) {
        configured.filterDropdown = ({
          selectedKeys,
          setSelectedKeys,
          confirm,
        }) => (
          <Input.Search
            autoFocus
            allowClear
            value={String(selectedKeys[0] ?? "")}
            placeholder={t("筛选此列")}
            onChange={(event) =>
              setSelectedKeys(event.target.value ? [event.target.value] : [])
            }
            onSearch={() => confirm()}
            style={{ padding: 8, width: 210 }}
          />
        );
        configured.onFilter = (needle, row) =>
          String(readValue(row, dataIndex) ?? "")
            .toLocaleLowerCase()
            .includes(String(needle).toLocaleLowerCase());
      }
    }
    if (widths[key]) configured.width = widths[key];
    configured.onHeaderCell = (col) => ({
      ...column.onHeaderCell?.(col),
      "data-width-key": key,
      "data-width-title": typeof title === "string" ? title : key,
    });
    return [configured];
  });
}

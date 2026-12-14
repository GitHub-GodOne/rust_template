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
  resize: (key: string, width: number) => void,
  local: boolean,
): ColumnsType<T> {
  return columns.flatMap((column, index): ColumnsType<T> => {
    const key = columnKey(column, index);
    if (hidden.includes(key)) return [];
    if (
      "children" in column ||
      typeof column.title !== "string" ||
      column.title === t("操作") ||
      column.key === "actions"
    )
      return [column];
    const { dataIndex, title } = column;
    const configured = {
      ...column,
      key,
      className: [column.className, "exportable-column"]
        .filter(Boolean)
        .join(" "),
    };
    if (dataIndex !== undefined) {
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
    const bounded = (width: number) =>
      resize(key, Math.max(64, Math.min(1200, width)));
    configured.title = (
      <>
        {title}
        <button
          type="button"
          className="table-column-grip"
          aria-label={t("调整列宽：{0}", title)}
          onClick={(event) => event.stopPropagation()}
          onPointerDown={(event) => {
            event.preventDefault();
            event.stopPropagation();
            const handle = event.currentTarget;
            const start = event.clientX;
            const width = handle.closest("th")?.offsetWidth ?? 120;
            handle.setPointerCapture(event.pointerId);
            handle.onpointermove = (move) => {
              handle.style.transform = `translateX(${move.clientX - start}px)`;
            };
            handle.onpointerup = (end) => {
              bounded(width + end.clientX - start);
            };
            handle.onlostpointercapture = () => {
              handle.style.transform = "";
              handle.onpointermove = null;
              handle.onpointerup = null;
            };
          }}
          onKeyDown={(event) => {
            if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
            event.preventDefault();
            event.stopPropagation();
            bounded(
              (event.currentTarget.closest("th")?.offsetWidth ?? 120) +
                (event.key === "ArrowRight" ? 16 : -16),
            );
          }}
        />
      </>
    );
    return [configured];
  });
}

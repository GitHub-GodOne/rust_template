import type { ColumnsType, ColumnType } from "antd/es/table";
import {
  isValidElement,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { flushSync } from "react-dom";
import { t } from "../../i18n";
import { downloadTable } from "../../utils/tableExport/downloadTable";
import type {
  ExportCell,
  ExportFormat,
} from "../../utils/tableExport/workbook";
import { readValue } from "./tableColumns";

function renderCell<T>(
  col: ColumnType<T>,
  record: T,
  index: number,
): ReactNode {
  const value = readValue(record, col.dataIndex);
  if (!col.render) return value == null ? "" : String(value);
  const rendered = col.render(value, record, index);
  return rendered &&
    typeof rendered === "object" &&
    !isValidElement(rendered) &&
    "children" in rendered
    ? rendered.children
    : (rendered as ReactNode);
}

/** Render bounded batches inside the real table's provider tree so formatted and masked columns match the screen. */
export function useTableDownload<T extends object>() {
  const host = useRef<HTMLTableElement>(null);
  const [batch, setBatch] = useState<ReactNode>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  async function save(
    records: readonly T[],
    columns: ColumnsType<T>,
    format: ExportFormat,
  ) {
    const fields = columns.filter(
      (c): c is ColumnType<T> => !("children" in c),
    );
    const rows: ExportCell[][] = [fields.map((c) => String(c.title))];
    try {
      for (let start = 0; start < records.length; start += 80) {
        if (!mounted.current) return;
        const slice = records.slice(start, start + 80);
        flushSync(() =>
          setBatch(
            slice.map((record, i) => (
              <tr key={i}>
                {fields.map((col, j) => (
                  <td key={j}>{renderCell(col, record, start + i)}</td>
                ))}
              </tr>
            )),
          ),
        );
        for (const [i, tr] of Array.from(host.current!.rows).entries()) {
          rows.push(
            Array.from(tr.cells, (td, j) => {
              const value = readValue(slice[i], fields[j].dataIndex);
              const text = td.innerText.trim();
              const checked = td
                .querySelector('[role="switch"],[role="checkbox"]')
                ?.getAttribute("aria-checked");
              if (checked != null) return checked === "true";
              if (typeof value === "number" && String(value) === text)
                return value;
              if (typeof value === "boolean" && String(value) === text)
                return value;
              return text;
            }),
          );
        }
        if (format === "xlsx" && rows.length * fields.length > 1_000_000)
          throw new Error(
            t("数据超出 Excel 导出限制，请缩小查询范围或使用 CSV"),
          );
        await new Promise((resolve) => setTimeout(resolve, 0));
      }
      if (mounted.current)
        await downloadTable(
          { rows },
          format,
          document.title + "-" + new Date().toISOString().slice(0, 10),
        );
    } finally {
      if (mounted.current) setBatch(null);
    }
  }
  const staging = batch && (
    <table ref={host} className="table-export-staging" aria-hidden="true">
      <tbody>{batch}</tbody>
    </table>
  );
  return { save, staging };
}

import { Workbook } from "exceljs";
import Papa from "papaparse";

export type ExportCell = string | number | boolean | null;
export type ExportFormat = "xlsx" | "csv";
export type ExportSource = { rows: ExportCell[][] } | { csv: Blob };

export async function encodeTable(source: ExportSource, format: ExportFormat) {
  if ("csv" in source && source.csv.size > 40 * 1024 * 1024)
    throw new RangeError();
  let rows: ExportCell[][];
  if ("csv" in source) {
    const parsed = Papa.parse<string[]>(
      (await source.csv.text()).replace(/^\uFEFF/, ""),
      { delimiter: "," },
    );
    if (parsed.errors.length) throw new Error(parsed.errors[0].message);
    rows = parsed.data;
    const last = rows[rows.length - 1];
    if (last?.length === 1 && last[0] === "") rows.pop();
  } else {
    rows = source.rows;
  }
  if (format === "csv") {
    return new TextEncoder().encode(
      `\uFEFF${Papa.unparse(rows, { escapeFormulae: true })}`,
    ).buffer;
  }
  const workbook = new Workbook();
  const sheet = workbook.addWorksheet("Data", {
    views: [{ state: "frozen", ySplit: 1 }],
  });
  let count = 0;
  let width = 0;
  for (const row of rows) {
    count += row.length;
    if (
      count > 1000000 ||
      row.length > 16384 ||
      rows.length > 1048576 ||
      row.some((value) => typeof value === "string" && value.length > 32767)
    )
      throw new RangeError();
    sheet.addRow(row);
    width = Math.max(width, row.length);
  }
  if (rows.length && width) {
    sheet.autoFilter = {
      from: { row: 1, column: 1 },
      to: { row: 1, column: width },
    };
    sheet.getRow(1).font = { bold: true };
    for (let index = 0; index < width; index++) {
      let chars = 8;
      for (let r = 0; r < Math.min(rows.length, 100); r++) {
        chars = Math.max(
          chars,
          String(rows[r][index] ?? "").replace(/[\u0100-\uffff]/g, "xx").length,
        );
      }
      sheet.getColumn(index + 1).width = Math.min(chars + 2, 52);
    }
  }
  const bytes = await workbook.xlsx.writeBuffer();
  return new Uint8Array(bytes).buffer;
}

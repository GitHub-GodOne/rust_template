import { downloadTable, saveBlob } from "../utils/tableExport/downloadTable";
import type { ExportFormat } from "../utils/tableExport/workbook";
import { apiClient } from "./client";

function filenameFromDisposition(header?: string) {
  const match = /filename="?([^";]+)"?/i.exec(header ?? "");
  return match?.[1];
}

/** Downloads a CSV export endpoint as a file; returns the row count. */
export async function downloadCsv(
  path: string,
  params: Record<string, unknown>,
  fallbackName: string,
  format: ExportFormat = "csv",
) {
  const response = await apiClient.get<Blob>(path, {
    params,
    responseType: "blob",
    timeout: 5 * 60_000,
  });
  const name =
    filenameFromDisposition(response.headers["content-disposition"]) ??
    fallbackName;
  if (format === "xlsx") {
    await downloadTable({ csv: response.data }, format, name);
  } else {
    saveBlob(response.data, name);
  }
  return Number(response.headers["x-total-count"] ?? 0);
}

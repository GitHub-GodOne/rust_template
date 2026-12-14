import { t } from "../../i18n";
import type { ExportFormat, ExportSource } from "./workbook";

export function saveBlob(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  document.body.append(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 30000);
}

export async function downloadTable(
  source: ExportSource,
  format: ExportFormat,
  name: string,
) {
  const worker = new Worker(new URL("./workbook.worker.ts", import.meta.url));
  try {
    const bytes = await new Promise<ArrayBuffer>((resolve, reject) => {
      worker.onmessage = ({ data }) =>
        data.bytes
          ? resolve(data.bytes)
          : reject(
              new Error(
                data.error === "limit"
                  ? t("数据超出 Excel 导出限制，请缩小查询范围或使用 CSV")
                  : t("无法生成导出文件"),
              ),
            );
      worker.onerror = () => reject(new Error(t("无法生成导出文件")));
      worker.onmessageerror = () => reject(new Error(t("无法生成导出文件")));
      worker.postMessage({ source, format });
    });
    const type =
      format === "xlsx"
        ? "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        : "text/csv;charset=utf-8";
    saveBlob(
      new Blob([bytes], { type }),
      `${name.replace(/\.(xlsx|csv)$/i, "")}.${format}`,
    );
  } finally {
    worker.terminate();
  }
}

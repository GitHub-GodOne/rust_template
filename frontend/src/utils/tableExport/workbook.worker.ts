import { type ExportFormat, type ExportSource, encodeTable } from "./workbook";

self.onmessage = async ({
  data,
}: MessageEvent<{ source: ExportSource; format: ExportFormat }>) => {
  try {
    const bytes = await encodeTable(data.source, data.format);
    self.postMessage({ bytes }, { transfer: [bytes] });
  } catch (error) {
    self.postMessage({
      error: error instanceof RangeError ? "limit" : "invalid",
    });
  }
};

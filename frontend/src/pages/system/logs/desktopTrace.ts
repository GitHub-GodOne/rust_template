export function traceId(input: string) {
  const value = input.trim().toLowerCase();
  return /^[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}$/.test(value) ? value : "";
}

type DesktopTrace = {
  time: string;
  system: string;
  operation: string;
  code: string;
  service?: string;
  network?: string;
  status?: number;
};

function parseLine(line: string, id: string): DesktopTrace | undefined {
  if (!line.toLowerCase().includes(id)) return;
  try {
    const r = JSON.parse(line);
    if (
      typeof r?.trace_id !== "string" ||
      traceId(r.trace_id) !== id ||
      ![r.time, r.system, r.operation, r.code].every(
        (v) => typeof v === "string",
      )
    )
      return;
    return {
      time: r.time,
      system: r.system,
      operation: r.operation,
      code: r.code,
      service:
        typeof r.service === "string"
          ? r.service.split(/[?#]/, 1)[0]
          : undefined,
      network: typeof r.network === "string" ? r.network : undefined,
      status: typeof r.status === "number" ? r.status : undefined,
    };
  } catch {
    // A partial line from an interrupted write must not hide later records.
  }
}

/** Scan one local file in bounded chunks, including UTF-8 characters split across chunks. */
export async function findDesktopTrace(
  file: Blob,
  id: string,
  signal: AbortSignal,
) {
  if (!traceId(id)) return;
  const decoder = new TextDecoder();
  const chunkSize = 64 * 1024;
  let pending = "";
  let skipLine = false;
  for (let start = 0; start < file.size; start += chunkSize) {
    const end = Math.min(start + chunkSize, file.size);
    const bytes = await file.slice(start, end).arrayBuffer();
    signal.throwIfAborted();
    const parts = decoder
      .decode(bytes, { stream: end < file.size })
      .split("\n");
    for (const [index, part] of parts.entries()) {
      if (!skipLine) {
        pending += part;
        skipLine = pending.length > chunkSize;
      }
      if (index === parts.length - 1 && end < file.size) continue;
      const found = skipLine ? undefined : parseLine(pending, id);
      if (found) return found;
      pending = "";
      skipLine = false;
    }
  }
}

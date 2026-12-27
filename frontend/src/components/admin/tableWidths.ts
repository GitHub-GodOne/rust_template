export type Widths = Record<string, number>;
export const boundedWidth = (n: number) =>
  Math.min(2400, Math.max(48, Math.round(n)));

// Use a stable key independent of locale, row data, filters and pagination.
// A separate record per table lets different pages save concurrently.
export function widthPreference(path: string, table: string, keys: string[]) {
  const identity = JSON.stringify([path, table, keys]);
  let a = 2166136261;
  let b = 5381;
  for (let i = 0; i < identity.length; i++) {
    const code = identity.charCodeAt(i);
    a = Math.imul(a ^ code, 16777619);
    b = Math.imul(b, 33) ^ code;
  }
  return `table_widths_${[a, b].map((n) => (n >>> 0).toString(16).padStart(8, "0")).join("")}`;
}

export function resizePair(
  widths: Widths,
  key: string,
  next: string | undefined,
  delta: number,
) {
  const start = widths[key];
  const width = boundedWidth(start + delta);
  const result = { ...widths, [key]: width };
  if (next && widths[next])
    result[next] = boundedWidth(widths[next] + start - width);
  return result;
}

export type CachedWidths = {
  widths: Widths;
  pending: boolean;
  updatedAt?: string;
};

export function widthCacheKey(pid: string, key: string) {
  return `gpt-images:table-widths:v1:${pid}:${key}`;
}

export function readWidths(key: string): CachedWidths | undefined {
  try {
    const raw = localStorage.getItem(key);
    if (!raw || raw.length > 32768) return;
    const item = JSON.parse(raw);
    if (
      !item?.widths ||
      typeof item.pending !== "boolean" ||
      (item.updatedAt !== undefined && typeof item.updatedAt !== "string") ||
      typeof item.widths !== "object" ||
      Array.isArray(item.widths)
    )
      return;
    const entries = Object.entries(item.widths);
    if (
      entries.length > 256 ||
      entries.some(
        ([name, n]) =>
          !name ||
          ["constructor", "__proto__", "prototype"].includes(name) ||
          typeof n !== "number" ||
          boundedWidth(n) !== n,
      )
    )
      return;
    return item;
  } catch {
    return;
  }
}
export function cacheWidths(key: string, item: CachedWidths) {
  try {
    localStorage.setItem(key, JSON.stringify(item));
  } catch {
    /* Account preferences still work in private mode. */
  }
}

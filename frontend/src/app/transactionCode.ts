import registry from "./transactionCodes.json";

const builtins: Record<string, string> = registry;

export function transactionKey(
  path: string | undefined,
  key: string,
  published: Record<string, string>,
) {
  const slug = path?.replace(/\/$/, "").split("/").pop() || key;
  const canonical = Object.hasOwn(published, key)
    ? key
    : Object.hasOwn(builtins, slug) ||
        path?.startsWith("/admin/system/") ||
        Object.hasOwn(published, slug)
      ? slug
      : key;
  return canonical;
}

export function transactionCode(
  path: string | undefined,
  key: string,
  published: Record<string, string>,
) {
  const canonical = transactionKey(path, key, published);
  if (Object.hasOwn(published, canonical)) return published[canonical];
  if (Object.hasOwn(builtins, canonical)) return builtins[canonical];
  let hash = 2166136261;
  for (const byte of new TextEncoder().encode(canonical))
    hash = Math.imul(hash ^ byte, 16777619);
  return String(500000 + ((hash >>> 0) % 500000));
}

export function transactionLabel(
  path: string | undefined,
  key: string,
  title: string,
  published: Record<string, string>,
) {
  return `${transactionCode(path, key, published)}-${title}`;
}

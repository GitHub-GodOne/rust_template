import { useAuthStore } from "../../../stores/auth";

export function useStorageScope() {
  return useAuthStore(({ user, tenant }) =>
    user ? `admin.storage.v1.${user.pid}.${tenant?.id ?? "-"}` : "",
  );
}

// Only remember identifiers. The server's latest list determines what can be opened.
export function lastStorage<T extends string | number>(
  scope: string,
  name: string,
  allowed: T[],
  fallback: T,
): T {
  try {
    const stored = scope && localStorage.getItem(`${scope}.${name}`);
    return allowed.find((id) => String(id) === stored) ?? fallback;
  } catch {
    return fallback;
  }
}

export function rememberStorage(
  scope: string,
  name: string,
  id: string | number,
) {
  if (!scope) return;
  try {
    localStorage.setItem(`${scope}.${name}`, String(id));
  } catch {
    /* Storage may be disabled in private browsing. */
  }
}

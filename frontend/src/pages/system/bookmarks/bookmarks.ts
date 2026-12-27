export type Bookmark = { id: string; url: string; title: string };
export const preference = "site_bookmarks";

export function parseSite(input: string): URL | undefined {
  const value = input.trim();
  if (!value || value.length > 4096 || /[\r\n\t]/.test(value)) return;
  try {
    const url = new URL(
      /^[a-z][\w+.-]*:/i.test(value) && !/^[^/:]+:\d+([/?#]|$)/.test(value)
        ? value
        : `https://${value}`,
    );
    if (
      !["http:", "https:"].includes(url.protocol) ||
      url.username ||
      url.password ||
      !url.hostname ||
      url.href.length > 4096
    )
      return;
    if (
      !url.hostname.includes(".") &&
      url.hostname !== "localhost" &&
      !url.hostname.startsWith("[") &&
      !value.includes("://")
    )
      return;
    return url;
  } catch {
    return;
  }
}
export function iconColor(host: string) {
  const colors = [
    "#4268b0",
    "#137d79",
    "#b55342",
    "#7c53a6",
    "#4a728d",
    "#896239",
    "#386b5c",
  ];
  let value = 0;
  for (const char of host) value = (value * 31 + char.charCodeAt(0)) >>> 0;
  return colors[value % colors.length];
}

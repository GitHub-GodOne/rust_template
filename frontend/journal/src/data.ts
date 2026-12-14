import { useEffect, useReducer, useState } from "react";

export interface Entry {
  slug: string;
  title: string;
  summary: string | null;
  category: string;
  category_slug: string;
  day: string;
  minutes: number;
  cover: string | null;
  views: number;
}
export type ArchiveEntry = Pick<
  Entry,
  "slug" | "title" | "category" | "category_slug" | "day"
>;
export interface JournalData {
  articles: Entry[];
  featured: Entry | null;
  categories: { slug: string; name: string; count: number }[];
  days: Record<string, number>;
  total: number;
  page: number;
  pages: number;
  article_count: number;
  tag_count: number;
}
export interface Article extends Omit<Entry, "category_slug" | "views"> {
  body: string;
  toc?: string[];
  comments: { author: string; body: string; created_at: string }[];
}
export class RequestError extends Error {
  constructor(readonly status: number) {
    super(status === 404 ? "没有找到这篇内容" : "暂时无法读取内容");
  }
}
export function useResource<T>(url: string | null, refresh = 0) {
  const [attempt, retry] = useReducer((value: number) => value + 1, 0);
  const key = JSON.stringify([url, refresh, attempt]);
  const [result, setResult] = useState<{
    key: string;
    data?: T;
    error?: Error;
  }>();
  useEffect(() => {
    if (!url) return;
    const controller = new AbortController();
    async function read(path: string) {
      try {
        const response = await fetch(path, {
          signal: controller.signal,
          headers: { Accept: "application/json" },
        });
        if (!response.ok) throw new RequestError(response.status);
        const data: T = await response.json();
        if (!controller.signal.aborted) setResult({ key, data });
      } catch (err) {
        if (!controller.signal.aborted)
          setResult({
            key,
            error: err instanceof Error ? err : new Error("读取失败"),
          });
      }
    }
    void read(url);
    return () => controller.abort();
  }, [key, url]);
  return {
    data: result?.key === key ? result.data : undefined,
    error: result?.key === key ? result.error : undefined,
    retry,
  };
}
export function journalUrl(params: URLSearchParams) {
  const query = new URLSearchParams();
  for (const key of ["q", "category", "date", "page"]) {
    const value = params.get(key);
    if (value) query.set(key, value);
  }
  return "/api/journal" + (query.size ? "?" + query : "");
}
export function allEntries(data: JournalData) {
  return data.featured
    ? [
        data.featured,
        ...data.articles.filter((a) => a.slug !== data.featured?.slug),
      ]
    : data.articles;
}
export function articlePath(slug: string) {
  return "/articles/" + encodeURIComponent(slug);
}
export function groupByDate<T extends { day: string }>(
  rows: T[],
  length: number,
) {
  const groups = new Map<string, T[]>();
  for (const row of [...rows].sort((a, b) => b.day.localeCompare(a.day))) {
    const key = row.day.slice(0, length);
    const group = groups.get(key);
    if (group) group.push(row);
    else groups.set(key, [row]);
  }
  return [...groups];
}
export function dated(day: string) {
  return day.slice(0, 10).replaceAll("-", ".");
}
export function imageSource(cover: string | null, fallback: string) {
  if (!cover) return fallback;
  if (/^(hero|architecture|desk|forest|coast)(\.jpg)?$/.test(cover)) {
    return "/images/" + cover.replace(/(\.jpg)?$/, ".jpg");
  }
  try {
    const url = new URL(cover, location.origin);
    if (
      url.origin === location.origin &&
      ["https:", "http:"].includes(url.protocol)
    ) {
      if (
        /\/(?:journal|images)\/(hero|architecture|desk|forest|coast)\.jpg$/.test(
          url.pathname,
        )
      ) {
        return "/images/" + url.pathname.split("/").pop();
      }
      return url.pathname + url.search;
    }
    if (
      ["https:", "http:"].includes(url.protocol) &&
      !url.username &&
      !url.password
    )
      return url.href;
  } catch {
    /* An unavailable cover uses the bundled photograph. */
  }
  return fallback;
}
export const photos = ["forest", "desk", "coast", "architecture"].map(
  (name) => "/images/" + name + ".jpg",
);

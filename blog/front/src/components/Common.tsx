import { useState, type ReactNode } from "react";
import { Link, useSearchParams } from "react-router-dom";
import {
  ArrowLeft,
  ArrowRight,
  CalendarDays,
  Clock3,
  Eye,
  Inbox,
  X,
} from "lucide-react";
import { dated, imageSource, type Entry, type JournalData } from "../data";
import { Calendar } from "./Calendar";
import { Modal } from "./Modal";

export function Photo({
  cover,
  fallback,
  eager = false,
}: { cover: string | null; fallback: string; eager?: boolean }) {
  return (
    <img
      alt=""
      src={imageSource(cover, fallback)}
      loading={eager ? "eager" : "lazy"}
      decoding="async"
      onError={(e) => {
        if (e.currentTarget.getAttribute("src") !== fallback)
          e.currentTarget.src = fallback;
      }}
    />
  );
}
export function Meta({
  article,
}: {
  article: Pick<Entry, "day" | "minutes"> & Partial<Pick<Entry, "views">>;
}) {
  return (
    <div className="meta">
      <time dateTime={article.day}>{dated(article.day)}</time>
      <span>
        <Clock3 />
        {article.minutes} 分钟
      </span>
      {article.views != null && (
        <span>
          <Eye />
          {article.views}
        </span>
      )}
    </div>
  );
}
export function Status({
  title,
  retry,
  children,
}: { title: string; retry?: () => void; children?: ReactNode }) {
  return (
    <section className="status panel" role="status">
      <Inbox size={25} />
      <h2>{title}</h2>
      {children}
      {retry && (
        <button className="button" onClick={retry}>
          重新加载
        </button>
      )}
    </section>
  );
}
export function useFilters() {
  const [params, setParams] = useSearchParams();
  function change(key: string, value: string) {
    const next = new URLSearchParams(params);
    if (key !== "page") next.delete("page");
    if (value) next.set(key, value);
    else next.delete(key);
    setParams(next);
  }
  return { params, change };
}
export function Filters({
  data,
  hasSidebar = false,
}: { data: JournalData; hasSidebar?: boolean }) {
  const { params, change } = useFilters();
  const [open, setOpen] = useState(false);
  const category = params.get("category") || "";
  return (
    <div className="filter-area">
      <div className="filter-bar">
        <nav aria-label="文章分类" className="chips">
          <button
            className={!category ? "chip active" : "chip"}
            aria-pressed={!category}
            onClick={() => change("category", "")}
          >
            全部
          </button>
          {data.categories.map((c) => (
            <button
              key={c.slug}
              className={category === c.slug ? "chip active" : "chip"}
              aria-pressed={category === c.slug}
              onClick={() => change("category", c.slug)}
            >
              {c.name}
            </button>
          ))}
        </nav>
        <button
          className={
            "chip date-toggle" + (hasSidebar ? " mobile-calendar" : "")
          }
          onClick={() => setOpen(true)}
        >
          <CalendarDays size={15} />
          日期
        </button>
      </div>
      {(params.get("date") ||
        params.get("q") ||
        (category && !data.categories.some((c) => c.slug === category))) && (
        <div className="selected-filters">
          {[
            "q",
            "date",
            ...(data.categories.some((c) => c.slug === category)
              ? []
              : ["category"]),
          ].map(
            (key) =>
              params.get(key) && (
                <button
                  className="chip"
                  key={key}
                  aria-label={"清除筛选 " + params.get(key)}
                  onClick={() => change(key, "")}
                >
                  {params.get(key)}
                  <X size={13} />
                </button>
              ),
          )}
        </div>
      )}
      {open && (
        <Modal title="按日期查看" close={() => setOpen(false)}>
          <Calendar
            selected={params.get("date")}
            days={data.days}
            onSelect={(day) => {
              setOpen(false);
              change("date", day);
            }}
          />
        </Modal>
      )}
    </div>
  );
}
export function Pager({ data }: { data: JournalData }) {
  const { params } = useFilters();
  if (data.pages < 2) return null;
  function pageLink(page: number) {
    const next = new URLSearchParams(params);
    next.set("page", String(page));
    return "/?" + next;
  }
  return (
    <nav className="pager" aria-label="文章分页">
      {data.page > 1 && (
        <Link className="button" to={pageLink(data.page - 1)}>
          <ArrowLeft size={15} />
          上一页
        </Link>
      )}
      <span>
        {data.page} / {data.pages}
      </span>
      {data.page < data.pages && (
        <Link className="button" to={pageLink(data.page + 1)}>
          下一页
          <ArrowRight size={15} />
        </Link>
      )}
    </nav>
  );
}
export function EmptyEntries() {
  const { params } = useFilters();
  return (
    <Status title={params.size ? "没有符合条件的文章" : "还没有发布的文章"}>
      {!!params.size && (
        <Link className="text-link" to="/">
          查看全部文章
        </Link>
      )}
    </Status>
  );
}
export function BackLink() {
  return (
    <Link className="back-link" to="/archive">
      <ArrowLeft size={16} />
      文章归档
    </Link>
  );
}

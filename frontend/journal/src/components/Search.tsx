import { useEffect, useState } from "react";
import { ArrowRight, CornerDownLeft, Search as SearchIcon } from "lucide-react";
import { Link, useNavigate, useSearchParams } from "react-router-dom";
import {
  allEntries,
  articlePath,
  dated,
  journalUrl,
  useResource,
  type JournalData,
} from "../data";
import { Modal } from "./Modal";

export function SearchDialog({ close }: { close: () => void }) {
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const [query, setQuery] = useState(params.get("q") || "");
  const [debounced, setDebounced] = useState(query.trim());
  useEffect(() => {
    const timer = setTimeout(() => setDebounced(query.trim()), 180);
    return () => clearTimeout(timer);
  }, [query]);
  const search = query.trim();
  const path = journalUrl(
    new URLSearchParams(debounced ? { q: debounced } : undefined),
  );
  const { data, error, retry } = useResource<JournalData>(path);
  const waiting = search !== debounced || (!data && !error);
  const rows = data ? allEntries(data).slice(0, 6) : [];
  const destination = search ? "/?" + new URLSearchParams({ q: search }) : "/";
  return (
    <Modal title="搜索文章" close={close}>
      <form
        className="search-input"
        onSubmit={(e) => {
          e.preventDefault();
          close();
          navigate(destination);
        }}
      >
        <SearchIcon size={18} />
        <input
          autoFocus
          type="search"
          aria-label="搜索关键词"
          value={query}
          placeholder="输入标题或关键词…"
          onChange={(e) => setQuery(e.target.value)}
        />
        <button
          title="查看全部结果"
          aria-label="查看全部结果"
          className="icon small"
        >
          <CornerDownLeft />
        </button>
      </form>
      <h3 className="search-heading">{search ? "匹配文章" : "最近文章"}</h3>
      <div className="search-results" aria-live="polite">
        {waiting ? (
          <p>正在搜索…</p>
        ) : error ? (
          <button className="text-link" onClick={retry}>
            搜索失败，点击重试
          </button>
        ) : rows.length ? (
          rows.map((a) => (
            <Link key={a.slug} to={articlePath(a.slug)} onClick={close}>
              <div>
                <strong>{a.title}</strong>
                <small>
                  {a.category} · {dated(a.day)}
                </small>
              </div>
              <ArrowRight size={15} />
            </Link>
          ))
        ) : (
          <p>{search ? "没有找到匹配文章" : "还没有发布的文章"}</p>
        )}
      </div>
      {search && (
        <Link className="search-all" to={destination} onClick={close}>
          查看全部搜索结果 <ArrowRight size={15} />
        </Link>
      )}
    </Modal>
  );
}

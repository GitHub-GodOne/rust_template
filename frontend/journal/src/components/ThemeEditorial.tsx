import { ArrowUpRight, Hash } from "lucide-react";
import { Link } from "react-router-dom";
import {
  articlePath,
  dated,
  type ArchiveEntry,
  type Article,
  type JournalData,
} from "../data";
import { Meta } from "./Common";
import "./theme-editorial.css";

export function ArticleHeading({ article }: { article: Article }) {
  return (
    <header className="edition-heading">
      <span className="category">{article.category}</span>
      <h1>{article.title}</h1>
      <Meta article={article} />
      {article.summary && <p>{article.summary}</p>}
    </header>
  );
}

export function Contents({ article }: { article: Article }) {
  if (!article.toc?.length) return null;
  return (
    <nav className="edition-contents" aria-label="本文目录">
      <h2>本文目录</h2>
      <ol>
        {article.toc.map((title, i) => {
          const anchor = `#section-${i + 1}`;
          return (
            <li key={anchor}>
              <a href={anchor}>{title}</a>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}

export function ColumnIndex({
  categories,
}: { categories: JournalData["categories"] }) {
  return (
    <section className="edition-index">
      <h2>分类索引</h2>
      {categories.map((c) => (
        <Link
          key={c.slug}
          to={`/?${new URLSearchParams({ category: c.slug })}`}
        >
          <Hash size={13} />
          <span>{c.name}</span>
          <small>{c.count}</small>
        </Link>
      ))}
    </section>
  );
}

export function IndexEntry({ entry }: { entry: ArchiveEntry }) {
  return (
    <Link className="edition-index-row" to={articlePath(entry.slug)}>
      <time dateTime={entry.day}>{dated(entry.day)}</time>
      <strong>{entry.title}</strong>
      <span>{entry.category}</span>
      <ArrowUpRight size={15} />
    </Link>
  );
}

import { useSiteName } from "../site";
import { BookMarked, ChevronRight, LibraryBig } from "lucide-react";
import { Link } from "react-router-dom";
import {
  allEntries,
  articlePath,
  groupByDate,
  type ArchiveEntry,
  type Article,
  type JournalData,
} from "../data";
import {
  BackLink,
  EmptyEntries,
  Filters,
  Meta,
  Pager,
  Status,
} from "../components/Common";
import { ArticleContent } from "../components/ArticleContent";
import {
  ArticleHeading,
  ColumnIndex,
  Contents,
  IndexEntry,
} from "../components/ThemeEditorial";
import type { BlogTheme } from "./registry";
import "./folio.css";

function Home({ data }: { data: JournalData }) {
  const siteName = useSiteName();
  const rows = allEntries(data);
  const recent = [...rows]
    .sort((a, b) => b.day.localeCompare(a.day))
    .slice(0, 5);
  return (
    <div className="folio-home">
      <section className="folio-sheet">
        <header className="folio-title">
          <LibraryBig />
          <h1>{siteName}</h1>
        </header>
        <Filters data={data} />
        {rows.map((a) => (
          <article key={a.slug} className="folio-entry">
            <h2>
              <Link to={articlePath(a.slug)}>{a.title}</Link>
            </h2>
            <div className="folio-byline">
              <span>{a.category}</span>
              <Meta article={a} />
            </div>
            {a.summary && <p>{a.summary}</p>}
            <Link className="folio-read" to={articlePath(a.slug)}>
              阅读全文
              <ChevronRight size={14} />
            </Link>
          </article>
        ))}
        {!rows.length && <EmptyEntries />}
        <Pager data={data} />
      </section>
      <aside className="folio-aside">
        {recent.length > 0 && (
          <section>
            <h2>
              <BookMarked size={16} />
              本页文章
            </h2>
            <ul>
              {recent.map((a) => (
                <li key={a.slug}>
                  <Link to={articlePath(a.slug)}>{a.title}</Link>
                </li>
              ))}
            </ul>
          </section>
        )}
        <ColumnIndex categories={data.categories} />
      </aside>
    </div>
  );
}
function Archive({ rows }: { rows: ArchiveEntry[] }) {
  const years = groupByDate(rows, 4);
  return (
    <div className="folio-archive">
      <section className="folio-sheet">
        <h1>文章归档</h1>
        {years.map(([year, entries]) => (
          <section key={year} id={`year-${year}`}>
            <h2>{year}</h2>
            {entries.map((a) => (
              <IndexEntry key={a.slug} entry={a} />
            ))}
          </section>
        ))}
        {!rows.length && <Status title="归档中还没有文章" />}
      </section>
      {years.length > 0 && (
        <aside className="folio-aside">
          <section>
            <h2>年份索引</h2>
            <ul>
              {years.map(([year, entries]) => (
                <li key={year}>
                  <a href={`#year-${year}`}>
                    {year} 年 · {entries.length} 篇
                  </a>
                </li>
              ))}
            </ul>
          </section>
        </aside>
      )}
    </div>
  );
}
function Detail({ article }: { article: Article }) {
  return (
    <div className="folio-detail">
      <article className="folio-sheet">
        <BackLink />
        <ArticleHeading article={article} />
        <ArticleContent article={article} />
      </article>
      <aside className="folio-aside">
        <Contents article={article} />
      </aside>
    </div>
  );
}
export default {
  Home,
  Archive,
  Article: Detail,
  Mark: LibraryBig,
  imprint: "TECHNICAL NOTES",
} satisfies BlogTheme;

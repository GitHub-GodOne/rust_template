import { ArrowDown, ArrowUpRight, Flower2, MoonStar } from "lucide-react";
import { Link } from "react-router-dom";
import {
  allEntries,
  articlePath,
  dated,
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
  useFilters,
} from "../components/Common";
import { ArticleContent } from "../components/ArticleContent";
import { Calendar } from "../components/Calendar";
import {
  ArticleHeading,
  ColumnIndex,
  Contents,
} from "../components/ThemeEditorial";
import type { BlogTheme } from "./registry";
import "./garden.css";

function Home({ data }: { data: JournalData }) {
  const { params, change } = useFilters();
  const groups = groupByDate(allEntries(data), 10);
  const landing =
    data.page === 1 &&
    !["q", "category", "date"].some((key) => params.get(key));
  return (
    <div className="garden-home">
      {landing && (
        <header className="garden-night">
          <img src="/images/moonhouse.webp" alt="" fetchPriority="high" />
          <div>
            <Flower2 size={28} />
            <h1>月下花园</h1>
            <a href="#garden-feed">
              进入手记 <ArrowDown size={16} />
            </a>
          </div>
        </header>
      )}
      <div className="garden-layout" id="garden-feed">
        <section className="garden-stream">
          <header className="garden-section">
            <MoonStar />
            <h2>花园手记</h2>
            <Link to="/archive">
              时间轴 <ArrowUpRight size={15} />
            </Link>
          </header>
          <Filters data={data} />
          {groups.map(([day, entries]) => (
            <section className="garden-day" key={day}>
              <time dateTime={day}>
                <b>{day.slice(8)}</b>
                {day.slice(0, 7).replace("-", " / ")}
              </time>
              <div>
                {entries.map((a) => (
                  <article key={a.slug}>
                    <span className="category">{a.category}</span>
                    <h3>
                      <Link to={articlePath(a.slug)}>{a.title}</Link>
                    </h3>
                    {a.summary && <p>{a.summary}</p>}
                    <Link className="garden-open" to={articlePath(a.slug)}>
                      展开全文 <ArrowUpRight size={13} />
                    </Link>
                  </article>
                ))}
              </div>
            </section>
          ))}
          {!groups.length && <EmptyEntries />}
          <Pager data={data} />
        </section>
        <aside className="garden-rail">
          <ColumnIndex categories={data.categories} />
          <Calendar
            days={data.days}
            selected={params.get("date")}
            onSelect={(day) => change("date", day)}
          />
        </aside>
      </div>
    </div>
  );
}
function Archive({ rows }: { rows: ArchiveEntry[] }) {
  return (
    <div className="garden-archive">
      <header className="garden-section">
        <Flower2 />
        <h1>花园时间轴</h1>
      </header>
      {groupByDate(rows, 7).map(([month, entries]) => (
        <section key={month}>
          <h2>{month.replace("-", " / ")}</h2>
          <ol>
            {entries.map((a) => (
              <li key={a.slug}>
                <time dateTime={a.day}>{dated(a.day).slice(5)}</time>
                <Link to={articlePath(a.slug)}>{a.title}</Link>
                <span>{a.category}</span>
              </li>
            ))}
          </ol>
        </section>
      ))}
      {!rows.length && <Status title="归档中还没有文章" />}
    </div>
  );
}
function Detail({ article }: { article: Article }) {
  return (
    <div className="garden-detail">
      <article>
        <BackLink />
        <ArticleHeading article={article} />
        <ArticleContent article={article} />
      </article>
      <aside className="garden-rail">
        <Contents article={article} />
      </aside>
    </div>
  );
}
export default {
  Home,
  Archive,
  Article: Detail,
  Mark: MoonStar,
  imprint: "MOONLIT GARDEN",
} satisfies BlogTheme;

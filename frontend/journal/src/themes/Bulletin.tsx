import { useSiteName } from "../site";
import { ArrowRight, Newspaper, Tag } from "lucide-react";
import { Link } from "react-router-dom";
import {
  allEntries,
  articlePath,
  photos,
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
  Photo,
  Status,
} from "../components/Common";
import { ArticleContent } from "../components/ArticleContent";
import {
  ArticleHeading,
  ColumnIndex,
  IndexEntry,
} from "../components/ThemeEditorial";
import type { BlogTheme } from "./registry";
import "./bulletin.css";

function Home({ data }: { data: JournalData }) {
  const siteName = useSiteName();
  const rows = allEntries(data);
  return (
    <div className="bulletin-home">
      <div className="bulletin-main">
        <header className="bulletin-banner">
          <div>
            <Newspaper size={28} />
            <h1>{siteName}</h1>
            <Link to="/archive">
              文章索引 <ArrowRight size={17} />
            </Link>
          </div>
          <Photo cover={null} fallback="/images/desk.jpg" eager />
        </header>
        <section className="bulletin-board">
          <h2>资讯列表</h2>
          <Filters data={data} />
          {rows.map((a, i) => (
            <Link
              className="bulletin-row"
              key={a.slug}
              to={articlePath(a.slug)}
            >
              <div className="bulletin-thumb">
                <Photo
                  cover={a.cover}
                  fallback={photos[i % photos.length]}
                  eager={i < 3}
                />
              </div>
              <div>
                <span className="category">{a.category}</span>
                <h3>{a.title}</h3>
                {a.summary && <p>{a.summary}</p>}
                <Meta article={a} />
              </div>
            </Link>
          ))}
          {!rows.length && <EmptyEntries />}
          <Pager data={data} />
        </section>
      </div>
      <aside className="bulletin-side">
        <section className="bulletin-profile">
          <Newspaper size={26} />
          <h2>{siteName}</h2>
          <div>
            <Link to="/archive">
              <b>{data.article_count}</b>文章
            </Link>
            <a href="#bulletin-categories">
              <b>{data.categories.length}</b>分类
            </a>
          </div>
        </section>
        <div id="bulletin-categories">
          <ColumnIndex categories={data.categories} />
        </div>
      </aside>
    </div>
  );
}
function Archive({ rows }: { rows: ArchiveEntry[] }) {
  const categories = new Map<string, ArchiveEntry[]>();
  for (const row of rows) {
    const group = categories.get(row.category_slug);
    if (group) group.push(row);
    else categories.set(row.category_slug, [row]);
  }
  return (
    <div className="bulletin-archive">
      <header>
        <Tag />
        <h1>分类索引</h1>
      </header>
      <div className="bulletin-sections">
        {[...categories].map(([key, entries]) => (
          <section className="bulletin-board" key={key}>
            <h2>
              {entries[0].category}
              <small>{entries.length} 篇</small>
            </h2>
            {entries.map((a) => (
              <IndexEntry key={a.slug} entry={a} />
            ))}
          </section>
        ))}
      </div>
      {!rows.length && <Status title="归档中还没有文章" />}
    </div>
  );
}
function Detail({ article }: { article: Article }) {
  return (
    <article className="bulletin-detail">
      <BackLink />
      <div className="bulletin-board">
        <ArticleHeading article={article} />
        <ArticleContent article={article} />
      </div>
    </article>
  );
}
export default {
  Home,
  Archive,
  Article: Detail,
  Mark: Newspaper,
  imprint: "DAILY BULLETIN",
} satisfies BlogTheme;

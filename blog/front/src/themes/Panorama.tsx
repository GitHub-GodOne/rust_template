import { Aperture, Flag, Trees } from "lucide-react";
import { Link } from "react-router-dom";
import {
  allEntries,
  articlePath,
  dated,
  groupByDate,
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
import type { BlogTheme } from "./registry";
import "./panorama.css";

function Home({ data }: { data: JournalData }) {
  const entries = allEntries(data);
  return (
    <div className="panorama-home">
      <header className="panorama-cover">
        <Photo cover={null} fallback="/images/forest.jpg" eager />
        <div>
          <Trees />
          <h1>林间放映室</h1>
          <Link to="/archive">浏览归档</Link>
        </div>
      </header>
      <div className="panorama-column">
        <Filters data={data} />
        {entries.map((a, i) => (
          <Link
            className="panorama-frame"
            key={a.slug}
            to={articlePath(a.slug)}
          >
            <Photo
              cover={a.cover}
              fallback={photos[(i + 2) % photos.length]}
              eager={i === 0}
            />
            {a.slug === data.featured?.slug && (
              <span className="panorama-pin">
                <Flag size={12} />
                精选
              </span>
            )}
            <div>
              <h2>{a.title}</h2>
              <p>
                {dated(a.day)} · {a.category}
              </p>
            </div>
          </Link>
        ))}
        {!entries.length && <EmptyEntries />}
        <Pager data={data} />
      </div>
    </div>
  );
}
function Archive({ rows }: { rows: ArchiveEntry[] }) {
  return (
    <div className="panorama-archive panorama-column">
      <header>
        <Aperture />
        <h1>影像年册</h1>
      </header>
      {groupByDate(rows, 7).map(([month, entries], i) => (
        <section key={month} className="panorama-month">
          <div className="panorama-strip">
            <Photo cover={null} fallback={photos[i % photos.length]} />
            <h2>{month.replace("-", " / ")}</h2>
          </div>
          {entries.map((a) => (
            <Link key={a.slug} to={articlePath(a.slug)}>
              <time dateTime={a.day}>{a.day.slice(8)} 日</time>
              <strong>{a.title}</strong>
            </Link>
          ))}
        </section>
      ))}
      {!rows.length && <Status title="归档中还没有文章" />}
    </div>
  );
}
function Detail({ article }: { article: Article }) {
  return (
    <article className="panorama-detail">
      <header className="panorama-cover">
        <Photo cover={article.cover} fallback="/images/coast.jpg" eager />
        <div>
          <span>{article.category}</span>
          <h1>{article.title}</h1>
          <Meta article={article} />
        </div>
      </header>
      <div className="panorama-column">
        <BackLink />
        <ArticleContent article={article} />
      </div>
    </article>
  );
}
export default {
  Home,
  Archive,
  Article: Detail,
  Mark: Trees,
  imprint: "WOODLAND CINEMA",
} satisfies BlogTheme;

import { useSiteName } from "../site";
import type { BlogTheme } from "./registry";
import "./journal.css";
import {
  Mountain,
  ArrowRight,
  ArrowUpRight,
  Bookmark,
  NotebookPen,
} from "lucide-react";
import { Link } from "react-router-dom";
import {
  articlePath,
  dated,
  groupByDate,
  photos,
  type Article,
  type ArchiveEntry,
  type Entry,
  type JournalData,
} from "../data";
import { ArticleContent } from "../components/ArticleContent";
import {
  BackLink,
  EmptyEntries,
  Filters,
  Meta,
  Pager,
  Photo,
  Status,
  useFilters,
} from "../components/Common";
import { MobileClock, Rail } from "../components/Rail";

function Hero({ entry }: { entry: Entry | null }) {
  const siteName = useSiteName();
  const content = (
    <>
      <div className="hero-image">
        <Photo eager cover={entry?.cover ?? null} fallback="/images/hero.jpg" />
      </div>
      <div className="hero-label">
        <Bookmark size={14} />
        {entry ? "本期精选" : "个人手记"}
      </div>
      <div className="hero-copy">
        {entry?.category && (
          <div className="hero-category">{entry.category}</div>
        )}
        <h1>{entry?.title || siteName}</h1>
        <p>{entry?.summary || (!entry && "写代码，也记日常。")}</p>
        {entry && (
          <div className="hero-bottom">
            <Meta article={entry} />
            <span className="hero-arrow">
              <ArrowUpRight size={20} />
            </span>
          </div>
        )}
      </div>
    </>
  );
  return entry ? (
    <Link className="journal-hero" to={articlePath(entry.slug)}>
      {content}
    </Link>
  ) : (
    <header className="journal-hero">{content}</header>
  );
}
export function JournalHome({ data }: { data: JournalData }) {
  const { params } = useFilters();
  const filtered = !!(
    params.get("q") ||
    params.get("date") ||
    params.get("category")
  );
  const rows = data.articles.filter((a) => a.slug !== data.featured?.slug);
  return (
    <div className="journal-layout">
      <div className="stream">
        <MobileClock />
        {(data.featured || (!filtered && data.page <= 1)) && (
          <Hero entry={data.featured} />
        )}
        <div className="section-head">
          <h2>
            <NotebookPen size={21} />
            {filtered ? "筛选结果" : "最新手记"}
          </h2>
          <span>{data.total} 篇文章</span>
        </div>
        <Filters data={data} hasSidebar />
        <div className="journal-rows">
          {rows.map((a, i) => (
            <Link key={a.slug} to={articlePath(a.slug)} className="journal-row">
              <div className="row-copy">
                <div className="category">{a.category}</div>
                <h3>{a.title}</h3>
                <p>{a.summary}</p>
                <Meta article={a} />
              </div>
              <div className="row-photo">
                <Photo cover={a.cover} fallback={photos[i % photos.length]} />
              </div>
            </Link>
          ))}
        </div>
        {!rows.length && !data.featured && <EmptyEntries />}
        <Pager data={data} />
      </div>
      <Rail data={data} />
    </div>
  );
}
export function JournalArchive({ rows }: { rows: ArchiveEntry[] }) {
  return (
    <div className="journal-archive">
      <div className="archive-title">
        <div className="section-rule" />
        <h1>文章归档</h1>
        <p>按时间收藏的 {rows.length} 篇手记</p>
      </div>
      {groupByDate(rows, 4).map(([year, entries]) => (
        <section className="year-block" key={year}>
          <h2>{year}</h2>
          <div>
            {entries.map((a) => (
              <Link
                key={a.slug}
                to={articlePath(a.slug)}
                className="archive-row"
              >
                <time dateTime={a.day}>{dated(a.day).slice(5)}</time>
                <strong>{a.title}</strong>
                <span>{a.category}</span>
                <ArrowUpRight size={16} />
              </Link>
            ))}
          </div>
        </section>
      ))}
      {!rows.length && <Status title="归档中还没有文章" />}
    </div>
  );
}
export function JournalArticle({ article }: { article: Article }) {
  return (
    <article className="journal-detail">
      <BackLink />
      <header className="journal-detail-head">
        <div className="detail-intro">
          <span className="category">{article.category}</span>
          <h1>{article.title}</h1>
          <p>{article.summary}</p>
          <Meta article={article} />
        </div>
        <div className="detail-image">
          <Photo eager cover={article.cover} fallback="/images/hero.jpg" />
        </div>
      </header>
      <ArticleContent article={article} />
      <Link className="end-link" to="/">
        回到手记首页 <ArrowRight size={16} />
      </Link>
    </article>
  );
}

export default {
  Home: JournalHome,
  Archive: JournalArchive,
  Article: JournalArticle,
  Mark: Mountain,
  imprint: "FIELD JOURNAL",
} satisfies BlogTheme;

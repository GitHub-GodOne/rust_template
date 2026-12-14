import type { BlogTheme } from "./registry";
import "./gallery.css";
import { Aperture, ArrowUpRight, Images } from "lucide-react";
import { Link } from "react-router-dom";
import {
  allEntries,
  articlePath,
  dated,
  groupByDate,
  photos,
  type Article,
  type ArchiveEntry,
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
} from "../components/Common";

export function GalleryHome({ data }: { data: JournalData }) {
  const rows = allEntries(data);
  return (
    <div className="gallery-home">
      <header className="gallery-mast">
        <div>
          <Aperture size={26} strokeWidth={1.5} />
          <h1>影像手记</h1>
        </div>
        <span>{data.total} 篇收录</span>
      </header>
      <Filters data={data} />
      <div className="photo-grid">
        {rows.map((a, i) => (
          <Link
            key={a.slug}
            className={"photo-card" + (!i ? " lead-photo" : "")}
            to={articlePath(a.slug)}
          >
            <figure>
              <Photo
                eager={i < 2}
                cover={a.cover}
                fallback={
                  !i ? "/images/hero.jpg" : photos[(i - 1) % photos.length]
                }
              />
              <figcaption>
                <span>{a.category}</span>
                <ArrowUpRight size={17} />
              </figcaption>
            </figure>
            <div className="photo-caption">
              <time dateTime={a.day}>{dated(a.day)}</time>
              <h2>{a.title}</h2>
              {!i && a.summary && <p>{a.summary}</p>}
            </div>
          </Link>
        ))}
      </div>
      {!rows.length && <EmptyEntries />}
      <Pager data={data} />
    </div>
  );
}
export function GalleryArchive({ rows }: { rows: ArchiveEntry[] }) {
  return (
    <div className="gallery-archive">
      <header className="gallery-mast">
        <div>
          <Images size={26} />
          <h1>手记索引</h1>
        </div>
        <span>{rows.length} 篇收录</span>
      </header>
      <div className="album-grid">
        {groupByDate(rows, 7).map(([month, entries]) => (
          <section className="album" key={month}>
            <header>
              <div>
                <small>{month.slice(0, 4)}</small>
                <h2>{month.slice(5)} 月</h2>
              </div>
              <span>{entries.length} 篇</span>
            </header>
            {entries.map((a) => (
              <Link key={a.slug} to={articlePath(a.slug)}>
                <time dateTime={a.day}>{a.day.slice(8, 10)}</time>
                <div>
                  <strong>{a.title}</strong>
                  <small>{a.category}</small>
                </div>
                <ArrowUpRight size={15} />
              </Link>
            ))}
          </section>
        ))}
      </div>
      {!rows.length && <Status title="归档中还没有文章" />}
    </div>
  );
}
export function GalleryArticle({ article }: { article: Article }) {
  return (
    <article className="gallery-detail">
      <BackLink />
      <div className="gallery-cover">
        <Photo cover={article.cover} fallback="/images/coast.jpg" eager />
      </div>
      <header className="gallery-detail-head">
        <span className="category">{article.category}</span>
        <h1>{article.title}</h1>
        <p>{article.summary}</p>
        <Meta article={article} />
      </header>
      <ArticleContent article={article} />
    </article>
  );
}

export default {
  Home: GalleryHome,
  Archive: GalleryArchive,
  Article: GalleryArticle,
  Mark: Aperture,
  imprint: "PHOTO JOURNAL",
} satisfies BlogTheme;

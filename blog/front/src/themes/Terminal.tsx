import type { BlogTheme } from "./registry";
import "./terminal.css";
import {
  ArrowUpRight,
  FileText,
  FolderTree,
  SquareTerminal,
} from "lucide-react";
import { Link } from "react-router-dom";
import {
  allEntries,
  articlePath,
  dated,
  groupByDate,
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
  Status,
} from "../components/Common";

export function TerminalHome({ data }: { data: JournalData }) {
  const groups = groupByDate(allEntries(data), 10);
  return (
    <div className="terminal-home">
      <header className="console-head">
        <div className="console-path">
          <SquareTerminal size={18} />
          journal / log
        </div>
        <h1>
          逐日开发日志
          <span className="cursor" aria-hidden="true" />
        </h1>
        <p>{data.total} 篇日志</p>
      </header>
      <Filters data={data} />
      {groups.map(([day, entries]) => (
        <section key={day} className="log-day">
          <h2>
            <span className="timeline-dot" />
            {dated(day)}
          </h2>
          <div className="log-list">
            {entries.map((a) => (
              <Link key={a.slug} to={articlePath(a.slug)}>
                <div className="log-title">
                  <span aria-hidden="true">›</span>
                  <h3>{a.title}</h3>
                  <ArrowUpRight size={16} />
                </div>
                <p>{a.summary}</p>
                <small>
                  [{a.category}] · {a.minutes} 分钟
                </small>
              </Link>
            ))}
          </div>
        </section>
      ))}
      {!groups.length && <EmptyEntries />}
      <Pager data={data} />
    </div>
  );
}
export function TerminalArchive({ rows }: { rows: ArchiveEntry[] }) {
  return (
    <div className="terminal-archive">
      <header className="console-head">
        <div className="console-path">
          <FolderTree size={18} />
          journal / archive
        </div>
        <h1>
          日志目录
          <span className="cursor" aria-hidden="true" />
        </h1>
        <p>{rows.length} 个条目</p>
      </header>
      <div className="tree">
        {groupByDate(rows, 7).map(([month, entries]) => (
          <section key={month}>
            <h2>
              <FolderTree size={17} />
              {month}/
            </h2>
            <div>
              {entries.map((a) => (
                <Link key={a.slug} to={articlePath(a.slug)}>
                  <FileText size={15} />
                  <time dateTime={a.day}>{a.day.slice(8, 10)}</time>
                  <strong>{a.title}</strong>
                  <small>[{a.category}]</small>
                </Link>
              ))}
            </div>
          </section>
        ))}
      </div>
      {!rows.length && <Status title="目录中还没有日志" />}
    </div>
  );
}
export function TerminalArticle({ article }: { article: Article }) {
  return (
    <article className="terminal-detail">
      <BackLink />
      <div className="terminal-window">
        <div className="file-tab">
          <FileText size={15} />
          {article.slug}.md
        </div>
        <header>
          <span className="category">[{article.category}]</span>
          <h1>{article.title}</h1>
          <p>{article.summary}</p>
          <Meta article={article} />
        </header>
        <ArticleContent article={article} />
      </div>
    </article>
  );
}

export default {
  Home: TerminalHome,
  Archive: TerminalArchive,
  Article: TerminalArticle,
  Mark: SquareTerminal,
  imprint: "DEV JOURNAL",
} satisfies BlogTheme;

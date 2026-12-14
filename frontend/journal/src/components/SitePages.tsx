import { useSiteName } from "../site";
import { useEffect } from "react";
import { Link } from "react-router-dom";
import { ArrowUpRight, BookOpen, FolderOpen, Mountain } from "lucide-react";
import {
  articlePath,
  dated,
  RequestError,
  useResource,
  type Article,
  type ArchiveEntry,
} from "../data";
import { ArticleContent } from "./ArticleContent";
import { Status } from "./Common";

export function Projects() {
  const { data, error, retry } = useResource<ArchiveEntry[]>("/api/archive");
  const name = useSiteName();
  useEffect(() => {
    document.title = "项目 · " + name;
  }, [name]);
  if (!data)
    return (
      <Status
        title={error ? "项目暂时无法加载" : "正在读取项目…"}
        retry={error ? retry : undefined}
      />
    );
  const entries = data.filter((a) => a.category_slug === "projects");
  return (
    <section className="info-page">
      <FolderOpen />
      <h1>项目</h1>
      {entries.map((a) => (
        <Link className="project-entry" key={a.slug} to={articlePath(a.slug)}>
          <strong>{a.title}</strong>
          <time>{dated(a.day)}</time>
          <ArrowUpRight size={17} />
        </Link>
      ))}
      {!entries.length && (
        <Status title="还没有发布的项目">
          <Link to="/archive">浏览文章归档</Link>
        </Status>
      )}
    </section>
  );
}

export function About() {
  const { data, error, retry } = useResource<Article>("/api/articles/about");
  const name = useSiteName();
  useEffect(() => {
    document.title = "关于我 · " + name;
  }, [name]);
  if (data)
    return (
      <article className="info-page">
        <Mountain />
        <h1>{data.title}</h1>
        <ArticleContent article={data} />
      </article>
    );
  if (!(error instanceof RequestError && error.status === 404))
    return (
      <Status
        title={error ? "作者信息暂时无法加载" : "正在读取…"}
        retry={error ? retry : undefined}
      />
    );
  return (
    <section className="info-page">
      <Mountain />
      <h1>关于{name}</h1>
      <p>写代码，也记日常。在这里收藏技术、设计与生活中的片段。</p>
      <Link className="text-link" to="/archive">
        <BookOpen size={16} /> 浏览手记
      </Link>
    </section>
  );
}

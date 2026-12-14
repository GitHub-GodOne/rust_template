import { SiteName, useSiteName } from "./site";
import { useEffect, useLayoutEffect, useState } from "react";
import {
  ArrowUp,
  BookOpen,
  Folders,
  Menu,
  Moon,
  Rss,
  Search,
  UserRound,
  Layers3,
  Sun,
} from "lucide-react";
import {
  Link,
  Navigate,
  NavLink,
  Route,
  Routes,
  useLocation,
  useParams,
  useSearchParams,
} from "react-router-dom";
import {
  articlePath,
  journalUrl,
  RequestError,
  useResource,
  type ArchiveEntry,
  type Article,
  type JournalData,
} from "./data";
import { Status } from "./components/Common";
import { SearchDialog } from "./components/Search";
import { Modal } from "./components/Modal";
import { themes } from "./themes/registry";
import { About, Projects } from "./components/SitePages";

function useTitle(title: string) {
  const name = useSiteName();
  useEffect(() => {
    document.title = title ? title + " · " + name : name;
  }, [title, name]);
}
function HomePage({ theme }: { theme: string }) {
  const [params] = useSearchParams();
  const { data, error, retry } = useResource<JournalData>(journalUrl(params));
  useTitle(params.get("q") ? "搜索「" + params.get("q") + "」" : "");
  const Home = themes[theme].Home;
  return data ? (
    <Home data={data} />
  ) : (
    <Status
      title={error ? "文章暂时无法加载" : "正在读取手记…"}
      retry={error ? retry : undefined}
    />
  );
}
function ArchivePage({ theme }: { theme: string }) {
  const { data, error, retry } = useResource<ArchiveEntry[]>("/api/archive");
  useTitle("文章归档");
  const Archive = themes[theme].Archive;
  return data ? (
    <Archive rows={data} />
  ) : (
    <Status
      title={error ? "归档暂时无法加载" : "正在读取归档…"}
      retry={error ? retry : undefined}
    />
  );
}
function ArticlePage({ theme }: { theme: string }) {
  const { slug } = useParams();
  const { data, error, retry } = useResource<Article>(
    "/api" + articlePath(slug || ""),
  );
  const Detail = themes[theme].Article;
  useTitle(data?.title || "阅读手记");
  if (data) return <Detail article={data} />;
  if (error instanceof RequestError && error.status === 404)
    return <NotFound article />;
  return (
    <Status
      title={error ? "文章暂时无法加载" : "正在读取文章…"}
      retry={error ? retry : undefined}
    />
  );
}
function NotFound({ article = false }: { article?: boolean }) {
  useTitle(article ? "未找到文章" : "未找到页面");
  return (
    <Status title={article ? "没有找到这篇文章" : "没有找到这个页面"}>
      <Link className="text-link" to="/">
        回到首页
      </Link>
    </Status>
  );
}
type Mode = "light" | "dark";
const colorKey = "journal.reader.appearance";
function savedMode(): Mode | null {
  try {
    const value = localStorage.getItem(colorKey);
    if (value === "light" || value === "dark") return value;
  } catch {
    /* Use the system preference when storage is unavailable. */
  }
  return null;
}
function useAppearance() {
  const [mode, setMode] = useState<Mode>(
    () =>
      savedMode() ||
      (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light"),
  );
  useEffect(() => {
    const media = matchMedia("(prefers-color-scheme: dark)");
    const update = () =>
      setMode(savedMode() || (media.matches ? "dark" : "light"));
    media.addEventListener("change", update);
    window.addEventListener("storage", update);
    return () => {
      media.removeEventListener("change", update);
      window.removeEventListener("storage", update);
    };
  }, []);
  function toggleMode() {
    const next = mode === "dark" ? "light" : "dark";
    setMode(next);
    try {
      localStorage.setItem(colorKey, next);
    } catch {
      /* The choice still applies in this tab. */
    }
  }
  return { mode, toggleMode };
}
function Navigation({ close }: { close?: () => void }) {
  return (
    <>
      <NavLink end to="/" onClick={close}>
        <BookOpen />
        首页
      </NavLink>
      <NavLink to="/archive" onClick={close}>
        <Folders />
        文章归档
      </NavLink>
      <NavLink to="/projects" onClick={close}>
        <Layers3 />
        项目
      </NavLink>
      <NavLink to="/about" onClick={close}>
        <UserRound />
        关于我
      </NavLink>
    </>
  );
}
export function App() {
  const { pathname, search } = useLocation();
  const [refresh, setRefresh] = useState(0);
  const site = useResource<{ name: string; theme: string }>(
    "/api/site",
    refresh,
  );
  const [lastName, setLastName] = useState(document.title);
  const name = site.data?.name || lastName;
  const [lastTheme, setLastTheme] = useState<string>("journal");
  const theme =
    site.data && Object.hasOwn(themes, site.data.theme)
      ? site.data.theme
      : lastTheme;
  const { mode, toggleMode } = useAppearance();
  const [dialog, setDialog] = useState<"search" | "nav" | null>(null);
  const { Mark, imprint } = themes[theme];
  useEffect(() => {
    setLastTheme(theme);
    setLastName(name);
  }, [theme, name]);
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.dataset.mode = mode;
  }, [theme, mode]);
  useEffect(() => {
    const updateSite = () => setRefresh((value) => value + 1);
    window.addEventListener("focus", updateSite);
    const handleKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setDialog((current) => (current === "search" ? null : "search"));
      }
    };
    window.addEventListener("keydown", handleKey);
    return () => {
      window.removeEventListener("keydown", handleKey);
      window.removeEventListener("focus", updateSite);
    };
  }, []);
  useEffect(() => {
    setDialog(null);
    window.scrollTo(0, 0);
  }, [pathname, search]);
  const close = () => setDialog(null);
  return (
    <SiteName.Provider value={name}>
      <a className="skip" href="#main">
        跳到正文
      </a>
      <header className="site-header">
        <div className="wrap header-inner">
          <Link className="brand" to="/">
            <span className="brand-mark">
              <Mark size={23} strokeWidth={1.7} />
            </span>
            <span className="brand-type">
              <strong>{name}</strong>
              <small>{imprint}</small>
            </span>
          </Link>
          <nav className="desktop-nav" aria-label="主导航">
            <Navigation />
          </nav>
          <div className="header-tools">
            <button
              className="search-trigger"
              onClick={() => setDialog("search")}
              aria-label="搜索文章"
            >
              <Search size={16} />
              <span>搜索文章</span>
              <kbd>
                {/Mac|iPhone|iPad/.test(navigator.platform) ? "⌘" : "Ctrl"} K
              </kbd>
            </button>
            <button
              className="icon"
              aria-label={
                mode === "light" ? "切换为深色外观" : "切换为浅色外观"
              }
              onClick={toggleMode}
            >
              {mode === "light" ? <Moon /> : <Sun />}
            </button>
            <button
              className="icon menu-trigger"
              aria-label="打开导航"
              onClick={() => setDialog("nav")}
            >
              <Menu />
            </button>
          </div>
        </div>
      </header>
      <main id="main" className="wrap main" tabIndex={-1}>
        {site.error && (
          <div className="site-notice" role="status">
            暂时无法读取站点主题 <button onClick={site.retry}>重试</button>
          </div>
        )}
        <Routes>
          <Route path="/" element={<HomePage theme={theme} />} />
          <Route
            path="/browse"
            element={<Navigate replace to={"/" + search} />}
          />
          <Route path="/projects" element={<Projects />} />
          <Route path="/about" element={<About />} />
          <Route path="/archive" element={<ArchivePage theme={theme} />} />
          <Route
            path="/articles/:slug"
            element={<ArticlePage theme={theme} />}
          />
          <Route path="*" element={<NotFound />} />
        </Routes>
      </main>
      <footer className="wrap site-footer">
        <Link to="/" className="footer-brand">
          <Mark size={18} />
          {name}
        </Link>
        <div>
          <a href="/feed.xml">
            <Rss size={14} />
            RSS
          </a>
          <button
            onClick={() => {
              window.scrollTo({ top: 0 });
              document.getElementById("main")?.focus({ preventScroll: true });
            }}
          >
            回到顶部
            <ArrowUp size={14} />
          </button>
        </div>
      </footer>
      {dialog === "search" && <SearchDialog close={close} />}
      {dialog === "nav" && (
        <Modal title="导航" close={close}>
          <nav className="mobile-nav" aria-label="移动导航">
            <Navigation close={close} />
          </nav>
        </Modal>
      )}
    </SiteName.Provider>
  );
}

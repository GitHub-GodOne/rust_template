import { useRef, useState, type FormEvent } from "react";
import { MessageSquare, Send } from "lucide-react";
import { articlePath, type Article } from "../data";

export function ArticleContent({ article }: { article: Article }) {
  return (
    <div className="reading-column">
      <section
        className="prose"
        aria-label="文章正文"
        dangerouslySetInnerHTML={{ __html: article.body }}
      />
      <Comments key={article.slug} article={article} />
    </div>
  );
}

function Comments({ article }: { article: Article }) {
  const [author, setAuthor] = useState("");
  const [message, setMessage] = useState("");
  const [state, setState] = useState<"ready" | "sending" | "done" | "error">(
    "ready",
  );
  const lock = useRef(false);
  const [feedback, setFeedback] = useState("");
  async function submit(event: FormEvent) {
    event.preventDefault();
    if (lock.current) return;
    if (!message.trim()) {
      setFeedback("请填写留言内容。");
      setState("error");
      return;
    }
    lock.current = true;
    setState("sending");
    setFeedback("");
    try {
      const response = await fetch(
        "/api" + articlePath(article.slug) + "/comments",
        {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            Accept: "application/json",
          },
          body: JSON.stringify({
            author: author.trim() || "匿名",
            message: message.trim(),
          }),
        },
      );
      if (!response.ok) throw new Error(String(response.status));
      setState("done");
      setMessage("");
      setFeedback("留言已提交，待审核通过后显示。");
    } catch {
      setState("error");
      setFeedback("提交失败，留言已保留，请稍后重试。");
    } finally {
      lock.current = false;
    }
  }
  return (
    <section className="comments">
      <h2>
        <MessageSquare size={20} />
        留言<span className="count">{article.comments.length}</span>
      </h2>
      {article.comments.length ? (
        <ol>
          {article.comments.map((c, i) => (
            <li key={i}>
              <div className="comment-by">
                <strong>{c.author || "匿名"}</strong>
                <time dateTime={c.created_at}>{c.created_at.slice(0, 10)}</time>
              </div>
              <p>{c.body}</p>
            </li>
          ))}
        </ol>
      ) : (
        <p className="muted">还没有公开留言。</p>
      )}
      <form onSubmit={submit} className="comment-form">
        <label htmlFor="author">
          称呼 <span className="muted">（选填）</span>
        </label>
        <input
          id="author"
          autoComplete="nickname"
          placeholder="匿名"
          value={author}
          disabled={state === "sending"}
          onChange={(e) => setAuthor(e.target.value)}
        />
        <label htmlFor="message">留言内容</label>
        <textarea
          id="message"
          rows={4}
          required
          placeholder="写下你的想法…"
          value={message}
          disabled={state === "sending"}
          onChange={(e) => {
            setMessage(e.target.value);
            if (feedback) setFeedback("");
          }}
        />
        <div className="comment-actions">
          <span className="muted">留言审核后公开</span>
          <button className="button solid" disabled={state === "sending"}>
            <Send size={15} />
            {state === "sending" ? "提交中…" : "提交留言"}
          </button>
        </div>
        <p className="feedback" role={state === "error" ? "alert" : "status"}>
          {feedback}
        </p>
      </form>
    </section>
  );
}

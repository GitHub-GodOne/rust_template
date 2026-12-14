import { useSiteName } from "../site";
import { useEffect, useState } from "react";
import { Clock3, Mountain, Rss } from "lucide-react";
import type { JournalData } from "../data";
import { Calendar } from "./Calendar";
import { useFilters } from "./Common";

const timeFormat = new Intl.DateTimeFormat("en-GB", {
  timeZone: "Asia/Shanghai",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hourCycle: "h23",
});
const dayFormat = new Intl.DateTimeFormat("zh-CN", {
  timeZone: "Asia/Shanghai",
  month: "long",
  day: "numeric",
  weekday: "long",
});
function useClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(timer);
  }, []);
  const time = timeFormat.format(now);
  return { now, time, hour: Number(time.slice(0, 2)) };
}
export function MobileClock() {
  const { now, time, hour } = useClock();
  const greeting =
    hour < 5
      ? "夜深了，注意休息"
      : hour < 11
        ? "早安"
        : hour < 14
          ? "中午好"
          : hour < 18
            ? "下午好"
            : "晚上好";
  return (
    <div className="mobile-clock">
      <span>{greeting}</span>
      <time dateTime={now.toISOString()}>{time}</time>
    </div>
  );
}
function Clock() {
  const { now, time } = useClock();
  return (
    <section className="clock-card">
      <div className="clock-head">
        <span>
          <Clock3 size={15} />
          上海时间
        </span>
        <small>UTC +08</small>
      </div>
      <time dateTime={now.toISOString()}>{time}</time>
      <p>{dayFormat.format(now)}</p>
    </section>
  );
}
export function Rail({ data }: { data: JournalData }) {
  const siteName = useSiteName();
  const { params, change } = useFilters();
  return (
    <aside className="rail" aria-label="手记侧栏">
      <section className="author panel">
        <div className="author-head">
          <div className="avatar">
            <Mountain size={27} strokeWidth={1.5} />
          </div>
          <div>
            <span className="muted tiny">站点信息</span>
            <h2>{siteName}</h2>
          </div>
          <a className="icon rss-icon" href="/feed.xml" aria-label="订阅 RSS">
            <Rss size={16} />
          </a>
        </div>
        <p>写代码，也记日常。在技术、设计与生活之间，收藏值得再读的瞬间。</p>
        <div className="author-stats">
          <div>
            <strong>{data.article_count}</strong>
            <span>篇文章</span>
          </div>
          <div>
            <strong>{data.tag_count}</strong>
            <span>个标签</span>
          </div>
        </div>
      </section>
      <Clock />
      <div className="rail-calendar">
        <Calendar
          days={data.days}
          selected={params.get("date")}
          onSelect={(day) => change("date", day)}
        />
      </div>
    </aside>
  );
}

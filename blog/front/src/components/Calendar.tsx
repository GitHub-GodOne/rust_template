import { useEffect, useState } from "react";
import { CalendarDays, ChevronLeft, ChevronRight } from "lucide-react";

function dayString(date: Date) {
  return [
    date.getFullYear(),
    String(date.getMonth() + 1).padStart(2, "0"),
    String(date.getDate()).padStart(2, "0"),
  ].join("-");
}
function monthStart(day: string | undefined) {
  const date = day ? new Date(day.slice(0, 7) + "-01T12:00:00") : new Date();
  if (Number.isNaN(date.getTime())) return monthStart(undefined);
  return new Date(date.getFullYear(), date.getMonth(), 1);
}

export function Calendar({
  days,
  selected,
  onSelect,
}: {
  days: Record<string, number>;
  selected: string | null;
  onSelect: (day: string) => void;
}) {
  const [month, setMonth] = useState<Date>(() =>
    monthStart(selected || undefined),
  );
  useEffect(() => {
    if (selected) setMonth(monthStart(selected));
  }, [selected]);
  const offset = (month.getDay() + 6) % 7;
  const today = dayString(new Date());
  const last = new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();
  const newest = Object.keys(days)
    .filter((day) => days[day] > 0)
    .sort()
    .at(-1);
  function move(delta: number) {
    setMonth(new Date(month.getFullYear(), month.getMonth() + delta, 1));
  }
  return (
    <section className="calendar panel">
      <h2 className="panel-heading">
        <CalendarDays size={17} />
        文章日历
      </h2>
      <div className="month-bar">
        <button
          title="返回本月"
          onClick={() => setMonth(monthStart(undefined))}
        >
          {month.getFullYear()} 年 {month.getMonth() + 1} 月
        </button>
        <div className="flex gap-1">
          <button
            className="icon small"
            aria-label="上个月"
            onClick={() => move(-1)}
          >
            <ChevronLeft />
          </button>
          <button
            className="icon small"
            aria-label="下个月"
            onClick={() => move(1)}
          >
            <ChevronRight />
          </button>
        </div>
      </div>
      <div className="cal-grid">
        {"一二三四五六日".split("").map((w) => (
          <span key={w} className="weekday">
            {w}
          </span>
        ))}
        {Array.from({ length: offset }, (_, i) => (
          <span key={"blank" + i} />
        ))}
        {Array.from({ length: last }, (_, i) => {
          const day = dayString(
            new Date(month.getFullYear(), month.getMonth(), i + 1),
          );
          const count = days[day] || 0;
          return (
            <button
              key={day}
              className={
                "cal-day" +
                (count ? " has-post" : "") +
                (selected === day ? " chosen" : "")
              }
              aria-label={day + "，" + count + " 篇文章"}
              aria-pressed={selected === day}
              aria-current={today === day ? "date" : undefined}
              onClick={() => onSelect(day)}
            >
              {i + 1}
            </button>
          );
        })}
      </div>
      <div className="cal-foot">
        <span>
          <i />
          有文章发布
        </span>
        {newest && (
          <button onClick={() => setMonth(monthStart(newest))}>
            最近发文月
          </button>
        )}
      </div>
    </section>
  );
}

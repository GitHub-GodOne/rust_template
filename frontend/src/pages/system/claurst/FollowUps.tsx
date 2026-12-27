import { t } from "../../../i18n";
import { nextSteps } from "./protocol";

export function ReplyOptions({
  options,
  onChoose,
}: { options: string[]; onChoose: (text: string) => void }) {
  const labels = [...new Set(options.map((v) => v.trim()).filter(Boolean))];
  if (!labels.length) return null;
  return (
    <div className="cl-choices">
      {labels.map((label) => (
        <button type="button" key={label} onClick={() => onChoose(label)}>
          <svg
            width="21"
            height="21"
            viewBox="0 0 24 24"
            fill="none"
            aria-hidden="true"
          >
            <path
              d="M8 5a5 5 0 0 0 0 10h12m-4-4 4 4-4 4"
              stroke="currentColor"
              strokeWidth="1.8"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
          <span>{label}</span>
        </button>
      ))}
    </div>
  );
}
export function FollowUps({
  reply,
  onChoose,
}: { reply: string; onChoose: (text: string) => void }) {
  const suggestions = nextSteps(reply);
  if (!suggestions.length) return null;
  return (
    <section className="cl-next" aria-label={t("继续提问")}>
      <ReplyOptions options={suggestions} onChoose={onChoose} />
    </section>
  );
}

import { Button } from "antd";
import type { Question } from "../../../api/admin/claurst";
import { t } from "../../../i18n";
import { ReplyOptions } from "./FollowUps";

export function QuestionCard({
  item,
  answer,
}: { item: Question; answer: (value: string) => void }) {
  return (
    <section className="cl-question" aria-live="polite">
      <header>
        <strong>{item.question}</strong>
        <Button type="text" onClick={() => answer("")}>
          {t("跳过")}
        </Button>
      </header>
      <ReplyOptions options={item.options ?? []} onChoose={answer} />
    </section>
  );
}

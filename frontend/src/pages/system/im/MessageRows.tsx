import { RobotOutlined } from "@ant-design/icons";
import { Fragment } from "react";
import type { ImMessage } from "../../../api/admin/im";
import { t } from "../../../i18n";
import { ImAvatar, MessageBody } from "./ImParts";
import { dividerTime, systemText } from "./imFormat";
export function mergeMessages(old: ImMessage[], incoming: ImMessage[]) {
  if (incoming.length === 0) return old;
  const byId = new Map(old.map((item) => [item.id, item]));
  for (const item of incoming) byId.set(item.id, item);
  return [...byId.values()].sort((a, b) => a.id - b.id);
}

export function MessageRows({
  messages,
  viewerId,
  attachmentBase,
  isGroup,
  scrollToBottomIfStuck,
}: {
  messages: ImMessage[];
  attachmentBase?: string;
  viewerId: number;
  isGroup: boolean;
  scrollToBottomIfStuck: () => void;
}) {
  return (
    <>
      {messages.map((item, index) => {
        const divider = dividerTime(
          item.created_at,
          messages[index - 1]?.created_at,
        );
        const time = divider ? <div className="im-time">{divider}</div> : null;
        if (item.kind === "system") {
          return (
            <Fragment key={item.id}>
              {time}
              <div className="im-system">{systemText(item.content)}</div>
            </Fragment>
          );
        }
        const mine = item.sender_id === viewerId;
        return (
          <Fragment key={item.id}>
            {time}
            <div className={`im-row${mine ? " is-mine" : ""}`}>
              {item.kind === "claurst" ? (
                <span className="im-bot-avatar">
                  <RobotOutlined />
                </span>
              ) : (
                <ImAvatar
                  id={item.sender_id ?? 0}
                  name={item.sender_name}
                  size={36}
                />
              )}
              <div className="im-bubble-column">
                {isGroup && !mine ? (
                  <span className="im-sender">
                    {item.sender_name ?? t("已删除用户")}
                  </span>
                ) : null}
                <div
                  className={`im-bubble is-${item.kind}`}
                  title={new Date(item.created_at).toLocaleString()}
                >
                  <MessageBody
                    message={item}
                    attachmentUrl={
                      attachmentBase
                        ? `${attachmentBase}/${item.id}`
                        : undefined
                    }
                    onMediaLoad={scrollToBottomIfStuck}
                  />
                </div>
              </div>
            </div>
          </Fragment>
        );
      })}
    </>
  );
}

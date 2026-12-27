import { ArrowLeftOutlined, SearchOutlined } from "@ant-design/icons";
import { Button, Empty, Input, Spin, Typography } from "antd";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { ImMessage } from "../../api/admin/im";
import { t } from "../../i18n";
import { useWorkspaceViewport } from "../../layouts/useWorkspaceViewport";
import { ConversationDivider } from "../system/im/ConversationDivider";
import { ImComposer } from "../system/im/ImComposer";
import { ImAvatar } from "../system/im/ImParts";
import { MessageRows, mergeMessages } from "../system/im/MessageRows";
import { useConversationDraft } from "../system/im/imDraft";
import { listTime, messagePreview } from "../system/im/imFormat";
import "../system/im/im.css";
import {
  type GuestActions,
  GuestError,
  guestRequest,
  guestUpload,
} from "./guest";

type Row = Omit<ImMessage, "conversation_id">;
export function GuestRoom({ space, url, onError }: GuestActions) {
  const { chat_images: images = false, chat_files: files = false } =
    space.permissions ?? {};
  const [active, setActive] = useState(true);
  const [search, setSearch] = useState("");
  const [uploading, setUploading] = useState(false);
  const [dragging, setDragging] = useState(false);
  const endpoint = `${url}/messages`;
  const root = useWorkspaceViewport();
  const list = useRef<HTMLDivElement>(null);
  const sticky = useRef(true);
  const restoreHeight = useRef<number>();
  const [items, setItems] = useState<ImMessage[]>([]);
  const [initial, setInitial] = useState(true);
  const [more, setMore] = useState(false);
  const [older, setOlder] = useState(false);
  const merge = useCallback(
    (rows: Row[]) => {
      setItems((old) =>
        mergeMessages(
          old,
          rows.map((row) => ({
            ...row,
            conversation_id: -space.id,
          })),
        ),
      );
    },
    [space.id],
  );
  const scroll = useCallback(() => {
    if (list.current && sticky.current)
      list.current.scrollTop = list.current.scrollHeight;
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: Reconcile scroll position after React has committed new message rows.
  useLayoutEffect(() => {
    if (list.current && restoreHeight.current !== undefined) {
      list.current.scrollTop +=
        list.current.scrollHeight - restoreHeight.current;
      restoreHeight.current = undefined;
    } else scroll();
  }, [items, scroll]);
  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    let after: number | undefined;
    let timer: number;
    async function poll() {
      let delay = 2000;
      try {
        if (document.hidden) return;
        const batch = await guestRequest<Row[]>(
          endpoint + (after === undefined ? "" : `?after=${after}`),
          undefined,
          signal,
        );
        if (signal.aborted) return;
        if (after === undefined) {
          setMore(batch.length === 60);
          setInitial(false);
        } else if (batch.length === 60) delay = 100;
        after = batch.at(-1)?.id ?? after ?? 0;
        if (batch.length) merge(batch);
      } catch (err) {
        if (!signal.aborted) onError(err);
        delay = 5000;
      } finally {
        if (!signal.aborted) timer = window.setTimeout(poll, delay);
      }
    }
    void poll();
    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [endpoint, merge, onError]);
  async function previous() {
    if (!items.length || older) return;
    setOlder(true);
    try {
      const rows = await guestRequest<Row[]>(
        `${endpoint}?before=${items[0].id}`,
      );
      if (rows.length) restoreHeight.current = list.current?.scrollHeight;
      merge(rows);
      setMore(rows.length === 60);
    } catch (err) {
      onError(err);
    } finally {
      setOlder(false);
    }
  }
  async function send(content: string) {
    try {
      const row = await guestRequest<Row>(endpoint, { content });
      sticky.current = true;
      merge([row]);
      return true;
    } catch (err) {
      onError(err);
      return false;
    }
  }
  async function attach(batch: File[]) {
    if (uploading || !batch.length) return;
    setUploading(true);
    try {
      for (const [index, file] of batch.entries()) {
        if (file.type.startsWith("image/") ? !images : !files) {
          onError(new GuestError(403, t("该入口未开放此操作")));
          continue;
        }
        if (index)
          await new Promise((resolve) => window.setTimeout(resolve, 450));
        const row = await guestUpload<Row>(`${url}/attachments`, file);
        sticky.current = true;
        merge([row]);
      }
    } catch (err) {
      onError(err);
    } finally {
      setUploading(false);
    }
  }
  const latest = items.at(-1);
  const { text: draft } = useConversationDraft(space.viewer.id, -space.id);
  return (
    <div
      className={`im-page public-room${active ? " has-active" : ""}`}
      ref={root}
    >
      <aside id="im-friends" className="im-sidebar">
        <div className="im-sidebar-head">
          <Input
            prefix={<SearchOutlined />}
            allowClear
            placeholder={t("搜索会话")}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
        <nav className="im-conversations" aria-label={t("会话")}>
          {space.name.toLowerCase().includes(search.trim().toLowerCase()) ? (
            <button
              type="button"
              className="im-conversation is-active"
              onClick={() => {
                setActive(true);
                requestAnimationFrame(scroll);
              }}
            >
              <ImAvatar id={space.id} name={space.name} group />
              <span className="im-conversation-text">
                <span className="im-conversation-top">
                  <span className="im-conversation-name">{space.name}</span>
                  <span className="im-conversation-time">
                    {listTime(latest?.created_at)}
                  </span>
                </span>
                <span className="im-conversation-preview">
                  {draft.trim() ? (
                    <>
                      <span className="im-draft-label">[{t("草稿")}]</span>{" "}
                      {draft.trim()}
                    </>
                  ) : (
                    messagePreview(latest, {
                      kind: "group",
                      viewer_id: space.viewer.id,
                    }) || t("公共群组")
                  )}
                </span>
              </span>
            </button>
          ) : (
            <Empty
              className="im-empty-list"
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description={t("没有匹配的会话")}
            />
          )}
        </nav>
      </aside>
      <ConversationDivider root={root} user={`public-${space.id}`} />
      <div className="im-main">
        <section
          className={`im-chat${dragging ? " is-dragging" : ""}`}
          onDragOver={(e) => {
            if (e.dataTransfer.types.includes("Files")) {
              e.preventDefault();
              setDragging(images || files);
            }
          }}
          onDragLeave={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node | null))
              setDragging(false);
          }}
          onDrop={(e) => {
            e.preventDefault();
            setDragging(false);
            if (images || files) void attach(Array.from(e.dataTransfer.files));
          }}
        >
          <header className="im-chat-header">
            <Button
              type="text"
              className="im-back"
              icon={<ArrowLeftOutlined />}
              aria-label={t("返回会话列表")}
              onClick={() => setActive(false)}
            />
            <div className="im-chat-title">
              <Typography.Text strong ellipsis>
                {space.name}
              </Typography.Text>
            </div>
            {uploading && <Spin size="small" />}
            <Typography.Text
              type="secondary"
              ellipsis
              style={{ maxWidth: "45%" }}
            >
              {space.viewer.name}
            </Typography.Text>
          </header>
          <div
            ref={list}
            className="im-messages"
            role="log"
            aria-live="polite"
            aria-label={t("聊天记录")}
            onScroll={(e) => {
              const el = e.currentTarget;
              sticky.current =
                el.scrollHeight - el.scrollTop - el.clientHeight < 60;
            }}
          >
            {initial ? (
              <div className="im-center">
                <Spin />
              </div>
            ) : (
              <>
                {more && (
                  <div className="im-more">
                    <Button type="link" loading={older} onClick={previous}>
                      {t("查看更早的消息")}
                    </Button>
                  </div>
                )}
                {!items.length && (
                  <div className="im-center im-muted">
                    {t("还没有消息，打个招呼吧")}
                  </div>
                )}
                <MessageRows
                  messages={items}
                  attachmentBase={`${url}/attachments`}
                  viewerId={space.viewer.id}
                  isGroup
                  scrollToBottomIfStuck={scroll}
                />
              </>
            )}
          </div>
          <ImComposer
            viewer={space.viewer.id}
            conversation={-space.id}
            limit={space.max_message_chars}
            onSend={send}
            allowImages={images}
            allowFiles={files}
            onFiles={images || files ? attach : undefined}
          />
          {dragging && (
            <div className="im-drop-hint">{t("松开即可发送文件")}</div>
          )}
        </section>
      </div>
    </div>
  );
}

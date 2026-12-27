import {
  FolderOpenOutlined,
  FullscreenExitOutlined,
  FullscreenOutlined,
  PictureOutlined,
  RobotOutlined,
  SendOutlined,
  SmileOutlined,
} from "@ant-design/icons";
import { Button, Input, Popover, Tooltip } from "antd";
import type { TextAreaRef } from "antd/es/input/TextArea";
import {
  type ClipboardEvent,
  type KeyboardEvent,
  useCallback,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { t } from "../../../i18n";
import { FollowUps } from "../claurst/FollowUps";

import { useConversationDraft } from "./imDraft";

const EMOJI =
  "😀 😁 😂 🤣 😊 😍 😘 😎 🤔 😅 😭 😡 😴 🙄 😮 🥳 👍 👎 👏 🙏 💪 👌 🤝 🎉 ❤️ 💔 🔥 ✨ 🌹 ☕ 🍺 🎂 ✅ ❌ ⭐ 📌 📎 ⏰ 💡 🚀".split(
    " ",
  );

type Props = {
  bot?: boolean;
  botReply?: string;
  viewer: number;
  conversation: number;
  limit?: number;
  onSend: (text: string) => Promise<boolean>;
  allowImages?: boolean;
  allowFiles?: boolean;
  onFiles?: (files: File[]) => Promise<void>;
};

export function ImComposer({
  bot,
  botReply,
  viewer,
  conversation,
  limit,
  onSend,
  onFiles,
  allowImages = true,
  allowFiles = true,
}: Props) {
  const {
    text: draft,
    write: setDraft,
    clearSent,
  } = useConversationDraft(viewer, conversation);
  const [sending, setSending] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [overflowing, setOverflowing] = useState(false);
  const inFlight = useRef(false);
  const fullInput = useRef<HTMLTextAreaElement>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const selection = useRef<[number, number] | null>(null);
  const countId = useId();
  const length = Array.from(draft.trimEnd()).length;
  const overLimit = limit !== undefined && length > limit;
  const inputRef = useRef<TextAreaRef>(null);
  const imageInputRef = useRef<HTMLInputElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const measureOverflow = useCallback(() => {
    const area = inputRef.current?.resizableTextArea?.textArea;
    setOverflowing(Boolean(area && area.scrollHeight > area.clientHeight + 1));
  }, []);
  useLayoutEffect(() => {
    const area = inputRef.current?.resizableTextArea?.textArea;
    if (!area) return;
    const observer = new ResizeObserver(measureOverflow);
    observer.observe(area);
    return () => observer.disconnect();
  }, [measureOverflow]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: A draft can overflow without changing the textarea's outer size.
  useLayoutEffect(() => {
    // Ant's autosize updates the textarea after its content has changed.
    const frame = requestAnimationFrame(measureOverflow);
    return () => cancelAnimationFrame(frame);
  }, [draft, measureOverflow]);

  const toggleEditor = (open: boolean) => {
    const area = open
      ? inputRef.current?.resizableTextArea?.textArea
      : fullInput.current;
    selection.current = area
      ? [area.selectionStart, area.selectionEnd]
      : [draft.length, draft.length];
    setExpanded(open);
  };
  useLayoutEffect(() => {
    if (expanded && dialog.current && !dialog.current.open)
      dialog.current.showModal();
    const range = selection.current;
    if (!range) return;
    const area = expanded
      ? fullInput.current
      : inputRef.current?.resizableTextArea?.textArea;
    area?.focus({ preventScroll: true });
    area?.setSelectionRange(...range);
    selection.current = null;
  }, [expanded]);
  const sendDraft = async () => {
    if (!draft.trim() || overLimit || inFlight.current) return;
    inFlight.current = true;
    setSending(true);
    try {
      if (await onSend(draft)) {
        clearSent(draft);
        if (fullInput.current?.value === draft) toggleEditor(false);
      } else if (fullInput.current) {
        // Surface the shared error dialog while retaining the unsent draft.
        toggleEditor(false);
      }
    } finally {
      inFlight.current = false;
      setSending(false);
      if (!fullInput.current) inputRef.current?.focus({ preventScroll: true });
    }
  };
  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (
      event.key === "Enter" &&
      !event.shiftKey &&
      (!expanded || event.ctrlKey || event.metaKey) &&
      event.nativeEvent.keyCode !== 229 &&
      !event.nativeEvent.isComposing
    ) {
      event.preventDefault();
      void sendDraft();
    }
  };

  const handlePaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const files = Array.from(event.clipboardData.files);
    if (onFiles && files.length > 0) {
      event.preventDefault();
      void onFiles(files);
    }
  };

  const insertEmoji = (emoji: string) => {
    const area = inputRef.current?.resizableTextArea?.textArea;
    const start = area?.selectionStart ?? draft.length;
    const end = area?.selectionEnd ?? draft.length;
    setDraft(`${draft.slice(0, start)}${emoji}${draft.slice(end)}`);
    window.requestAnimationFrame(() => {
      area?.focus();
      area?.setSelectionRange(start + emoji.length, start + emoji.length);
    });
  };

  const actions = (id: string) => (
    <div className="im-send">
      <span id={id} className={overLimit ? "im-count is-over" : "im-count"}>
        {length}
        {limit !== undefined && <> / {limit}</>}
      </span>
      <Button
        type="primary"
        icon={<SendOutlined />}
        loading={sending}
        disabled={!draft.trim() || overLimit}
        onClick={() => void sendDraft()}
      >
        {t("发送")}
      </Button>
    </div>
  );
  return (
    <footer className="im-composer">
      {bot && botReply && !draft && !sending && (
        <FollowUps
          reply={botReply}
          onChoose={(value) => {
            // The bot only sees this explicit mention. Show the short quote for review before sending.
            const excerpt = Array.from(botReply.trim()).slice(0, 160).join("");
            const prefix = `@Claurst ${value}`;
            const context = `「${excerpt}」`;
            setDraft(
              value &&
                (!limit || Array.from(prefix + context).length + 1 <= limit)
                ? `${prefix} ${context}`
                : prefix,
            );
            requestAnimationFrame(() =>
              inputRef.current?.focus({ cursor: "end" }),
            );
          }}
        />
      )}
      <div className="im-tools">
        <Popover
          trigger="click"
          placement="topLeft"
          content={
            <div className="im-emoji-grid">
              {EMOJI.map((emoji) => (
                <button
                  type="button"
                  key={emoji}
                  onClick={() => insertEmoji(emoji)}
                >
                  {emoji}
                </button>
              ))}
            </div>
          }
        >
          <Tooltip title={t("表情")}>
            <Button
              type="text"
              icon={<SmileOutlined />}
              aria-label={t("表情")}
            />
          </Tooltip>
        </Popover>
        {bot && (
          <Tooltip title="@Claurst">
            <Button
              type="text"
              icon={<RobotOutlined />}
              aria-label="@Claurst"
              onClick={() => {
                if (!/^@claurst(\s|：|:)/i.test(draft))
                  setDraft(`@Claurst ${draft}`);
                requestAnimationFrame(() =>
                  inputRef.current?.focus({ cursor: "end" }),
                );
              }}
            />
          </Tooltip>
        )}
        {onFiles && (
          <>
            {allowImages && (
              <Tooltip title={t("发送图片")}>
                <Button
                  type="text"
                  icon={<PictureOutlined />}
                  aria-label={t("发送图片")}
                  onClick={() => imageInputRef.current?.click()}
                />
              </Tooltip>
            )}
            {allowFiles && (
              <Tooltip title={t("发送文件")}>
                <Button
                  type="text"
                  icon={<FolderOpenOutlined />}
                  aria-label={t("发送文件")}
                  onClick={() => fileInputRef.current?.click()}
                />
              </Tooltip>
            )}
          </>
        )}
        {overflowing && (
          <Button
            type="text"
            className="im-expand"
            icon={<FullscreenOutlined />}
            title={t("全屏编辑")}
            aria-label={t("全屏编辑")}
            onClick={() => toggleEditor(true)}
          />
        )}
        {onFiles && (
          <>
            {allowImages && (
              <input
                ref={imageInputRef}
                type="file"
                accept="image/*"
                multiple
                hidden
                onChange={(event) => {
                  const files = Array.from(event.target.files ?? []);
                  event.target.value = "";
                  void onFiles(files);
                }}
              />
            )}
            {allowFiles && (
              <input
                ref={fileInputRef}
                type="file"
                multiple
                hidden
                onChange={(event) => {
                  const files = Array.from(event.target.files ?? []);
                  event.target.value = "";
                  void onFiles(files);
                }}
              />
            )}
          </>
        )}
      </div>
      <Input.TextArea
        ref={inputRef}
        className="im-input"
        value={draft}
        variant="borderless"
        autoSize={{ minRows: 1, maxRows: 5 }}
        aria-describedby={countId}
        aria-invalid={overLimit}
        status={overLimit ? "error" : undefined}
        placeholder={
          onFiles && allowImages && allowFiles
            ? t(
                "输入消息，Enter 发送，Shift+Enter 换行；可粘贴或拖入图片和文件",
              )
            : t("输入消息，Enter 发送，Shift+Enter 换行")
        }
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={handleKeyDown}
        onPaste={handlePaste}
      />
      {actions(countId)}
      {expanded && (
        <dialog
          ref={dialog}
          className="im-full-editor"
          aria-label={t("全屏编辑")}
          onCancel={(event) => {
            event.preventDefault();
            toggleEditor(false);
          }}
        >
          <header>
            <strong>{t("全屏编辑")}</strong>
            <Button
              type="text"
              icon={<FullscreenExitOutlined />}
              onClick={() => toggleEditor(false)}
            >
              {t("收起")}
            </Button>
          </header>
          <textarea
            ref={fullInput}
            aria-label={t("输入消息")}
            aria-invalid={overLimit}
            aria-describedby={`${countId}-full`}
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={handleKeyDown}
            onPaste={handlePaste}
          />
          {actions(`${countId}-full`)}
        </dialog>
      )}
    </footer>
  );
}

import {
  ArrowDownOutlined,
  ArrowUpOutlined,
  CloseOutlined,
  CopyOutlined,
  DeleteOutlined,
  EditOutlined,
  GlobalOutlined,
  HolderOutlined,
  LinkOutlined,
  LoadingOutlined,
  MoreOutlined,
  PlusOutlined,
  SearchOutlined,
  StarOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Dropdown,
  Empty,
  Input,
  Modal,
  Skeleton,
  Tooltip,
} from "antd";
import { useEffect, useRef, useState } from "react";
import { type ApiResponse, unwrap } from "../../../api/auth";
import { apiClient } from "../../../api/client";
import { fetchPreference, savePreference } from "../../../api/preferences";
import { t } from "../../../i18n";
import { moveListItem } from "../../../layouts/dock/dockConfig";
import { useAuthStore } from "../../../stores/auth";
import { createClientId } from "../../../utils/clientId";
import { copyText } from "../../../utils/copyText";
import { type Bookmark, iconColor, parseSite, preference } from "./bookmarks";
import "./bookmarks.css";

type Collection = { items: Bookmark[] };
async function readTitle(address: string, signal: AbortSignal) {
  const url = new URL(address);
  // Fragments can carry private share credentials and never go to the title reader.
  url.hash = "";
  const result = await apiClient.post<ApiResponse<{ title: string | null }>>(
    "/user/bookmarks/title",
    { url: url.href },
    { signal },
  );
  return unwrap(result.data).title;
}

function BookmarkForm({
  items,
  current,
  busy,
  save,
  cancel,
}: {
  items: Bookmark[];
  current?: Bookmark;
  busy: boolean;
  save: (item: Bookmark) => void;
  cancel: () => void;
}) {
  const [input, setInput] = useState(current?.url ?? "");
  const [title, setTitle] = useState(current?.title ?? "");
  const [loading, setLoading] = useState(false);
  const edited = useRef(!!current);
  const address = parseSite(input)?.href;
  const duplicate =
    !!address &&
    items.some((item) => item.id !== current?.id && item.url === address);
  const expanded = !!input.trim() || !!current;
  const host = address ? new URL(address).hostname : "";
  useEffect(() => {
    if (!address || address === current?.url || duplicate) {
      setLoading(false);
      return;
    }
    const controller = new AbortController();
    setLoading(true);
    const timer = window.setTimeout(async () => {
      try {
        const result = await readTitle(address, controller.signal);
        if (!controller.signal.aborted && !edited.current)
          setTitle(result?.trim() || "");
      } catch {
        // The hostname remains a usable default if the site is offline.
      } finally {
        if (!controller.signal.aborted) setLoading(false);
      }
    }, 380);
    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [address, current?.url, duplicate]);
  const disabled =
    busy || duplicate || !address || (loading && !edited.current);
  return (
    <form
      className="bm-form"
      onSubmit={(event) => {
        event.preventDefault();
        if (!address || disabled) return;
        save({
          id: current?.id ?? createClientId("bookmark"),
          url: address,
          title: title.trim() || host.slice(0, 200),
        });
      }}
    >
      <Input
        size="large"
        variant="borderless"
        autoFocus={!!current}
        allowClear
        aria-label={t("网址")}
        prefix={<LinkOutlined />}
        value={input}
        inputMode="url"
        placeholder={t("粘贴网址，自动识别网站标题")}
        onChange={(e) => {
          const value = e.target.value;
          const next = parseSite(value)?.href;
          const same = next && next === current?.url;
          setInput(value);
          if (next && next === address) return;
          edited.current = !!same;
          setTitle(same ? (current?.title ?? "") : "");
          setLoading(!!next && !same);
        }}
      />
      {expanded && (
        <>
          <Input
            size="large"
            variant="borderless"
            maxLength={200}
            aria-label={t("网站名称")}
            value={title}
            prefix={loading ? <LoadingOutlined /> : <GlobalOutlined />}
            placeholder={loading ? t("正在读取标题…") : host || t("网站名称")}
            onChange={(e) => {
              edited.current = true;
              setTitle(e.target.value);
            }}
          />
          <div className="bm-tools">
            <Button
              htmlType="submit"
              type="primary"
              icon={current ? <EditOutlined /> : <PlusOutlined />}
              disabled={disabled}
              loading={busy}
            >
              {current ? t("保存") : t("收藏")}
            </Button>
            <Button
              aria-label={t("取消")}
              icon={<CloseOutlined />}
              type="text"
              onClick={cancel}
            />
          </div>
        </>
      )}
      {expanded && (!address || duplicate) && (
        <span role="alert">
          {duplicate ? t("网址已收藏") : t("请输入有效的 HTTP 或 HTTPS 网址")}
        </span>
      )}
    </form>
  );
}

export default function BookmarksPage() {
  const pid = useAuthStore((state) => state.user?.pid);
  return <CollectionPage key={pid} pid={pid} />;
}
function CollectionPage({ pid }: { pid?: string }) {
  const client = useQueryClient();
  const queryKey = [preference, pid];
  const query = useQuery({
    queryKey,
    enabled: !!pid,
    queryFn: () => fetchPreference<Collection>(preference),
  });
  const [draft, setDraft] = useState<Bookmark>();
  const [reset, setReset] = useState(0);
  const [filter, setFilter] = useState("");
  const [drag, setDrag] = useState<string>();
  const [over, setOver] = useState<string>();
  const items = query.data?.value?.items ?? [];
  const editor = useRef<HTMLDivElement>(null);
  const close = () => {
    setDraft(undefined);
    setReset((v) => v + 1);
  };
  const write = useMutation({
    mutationFn: (next: Bookmark[]) =>
      savePreference(preference, { items: next }),
    onSuccess: (saved) => client.setQueryData(queryKey, saved),
  });
  const move = (id: string, to: number) => {
    const next = moveListItem(
      items,
      items.findIndex((item) => item.id === id),
      to,
    );
    if (next !== items && !write.isPending) write.mutate(next);
  };
  const finish = () => {
    setDrag(undefined);
    setOver(undefined);
  };
  const search = filter.toLowerCase().trim();
  const visible = items.filter(
    (item) =>
      !search || `${item.title} ${item.url}`.toLowerCase().includes(search),
  );
  if (query.isPending) return <Skeleton active />;
  if (!query.data)
    return (
      <Alert
        type="error"
        message={t("加载失败")}
        action={<Button onClick={() => query.refetch()}>{t("重试")}</Button>}
      />
    );
  return (
    <section className="bm-page">
      <header>
        <h2>
          <StarOutlined />
          {t("网址收藏")}
          <small>{items.length}</small>
        </h2>
        <Input
          prefix={<SearchOutlined />}
          allowClear
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder={t("搜索名称或网址")}
          aria-label={t("搜索名称或网址")}
        />
      </header>
      <div ref={editor}>
        <BookmarkForm
          key={draft?.id ?? reset}
          items={items}
          busy={write.isPending}
          current={draft}
          cancel={close}
          save={(item) =>
            write.mutate(
              draft
                ? items.map((row) => (row.id === item.id ? item : row))
                : [item, ...items],
              {
                onSuccess: () => {
                  close();
                  setFilter("");
                },
              },
            )
          }
        />
      </div>
      {visible.length === 0 ? (
        <div className="bm-empty">
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={search ? t("没有匹配的网址") : t("还没有收藏的网站")}
          />
        </div>
      ) : (
        <div className="bm-grid" aria-busy={write.isPending}>
          {visible.map((item) => {
            const url = parseSite(item.url);
            if (!url) return null;
            const host = url.host.replace(/^www\./, "");
            const index = items.indexOf(item);
            const movable = !search && !write.isPending;
            const color = iconColor(host);
            return (
              <article
                className={
                  over === item.id && drag !== item.id
                    ? "bm-card bm-over"
                    : "bm-card"
                }
                key={item.id}
                draggable={movable}
                onDragStart={(e) => {
                  e.dataTransfer.setData("text/plain", item.id);
                  e.dataTransfer.effectAllowed = "move";
                  setDrag(item.id);
                }}
                onDragOver={(e) => {
                  if (drag && movable) {
                    e.preventDefault();
                    setOver(item.id);
                  }
                }}
                onDrop={(e) => {
                  if (drag && movable) {
                    e.preventDefault();
                    move(drag, index);
                  }
                  finish();
                }}
                onDragEnd={finish}
              >
                <a
                  href={url.href}
                  title={item.title}
                  target="_blank"
                  rel="noreferrer noopener"
                  draggable={false}
                >
                  <span
                    className="bm-mark"
                    style={{ color, background: `${color}16` }}
                  >
                    {host[0]?.toUpperCase()}
                  </span>
                  <div>
                    <strong>{item.title}</strong>
                    <span>{host}</span>
                  </div>
                </a>
                <div className="bm-actions">
                  <Dropdown
                    trigger={["click"]}
                    placement="bottomRight"
                    menu={{
                      items: [
                        {
                          key: "edit",
                          icon: <EditOutlined />,
                          label: t("编辑"),
                          onClick: () => {
                            setDraft(item);
                            editor.current?.scrollIntoView({
                              block: "nearest",
                            });
                          },
                        },
                        {
                          key: "copy",
                          icon: <CopyOutlined />,
                          label: t("复制链接"),
                          onClick: () => void copyText(item.url),
                        },
                        { type: "divider" },
                        {
                          key: "up",
                          icon: <ArrowUpOutlined />,
                          label: t("前移"),
                          disabled: !movable || index === 0,
                          onClick: () => move(item.id, index - 1),
                        },
                        {
                          key: "down",
                          icon: <ArrowDownOutlined />,
                          label: t("后移"),
                          disabled: !movable || index === items.length - 1,
                          onClick: () => move(item.id, index + 1),
                        },
                        { type: "divider" },
                        {
                          key: "remove",
                          icon: <DeleteOutlined />,
                          danger: true,
                          label: t("删除"),
                          onClick: () =>
                            Modal.confirm({
                              title: t("删除这条收藏？"),
                              content: item.title,
                              okText: t("删除"),
                              cancelText: t("取消"),
                              okButtonProps: { danger: true },
                              onOk: async () => {
                                await write.mutateAsync(
                                  items.filter((row) => row.id !== item.id),
                                );
                                if (draft?.id === item.id) close();
                              },
                            }),
                        },
                      ],
                    }}
                  >
                    <Button
                      type="text"
                      icon={<MoreOutlined />}
                      aria-label={t("管理收藏 {0}", item.title)}
                      disabled={write.isPending}
                    />
                  </Dropdown>
                  {movable && (
                    <Tooltip title={t("拖动排序")}>
                      <HolderOutlined className="bm-grip" />
                    </Tooltip>
                  )}
                </div>
              </article>
            );
          })}
        </div>
      )}
    </section>
  );
}

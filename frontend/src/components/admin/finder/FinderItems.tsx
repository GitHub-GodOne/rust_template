import {
  AudioOutlined,
  CaretDownOutlined,
  CaretUpOutlined,
  CodeOutlined,
  FileExcelOutlined,
  FileImageOutlined,
  FileOutlined,
  FilePdfOutlined,
  FileTextOutlined,
  FileWordOutlined,
  FileZipOutlined,
  FolderFilled,
  MoreOutlined,
  PlayCircleOutlined,
} from "@ant-design/icons";
import { Descriptions, Drawer, Empty, Menu, Modal, Spin } from "antd";
import type { MenuProps } from "antd";
import {
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  useMemo,
  useState,
} from "react";
import { t } from "../../../i18n";
import { useActionMenu } from "../useActionMenu";
import type { FinderView } from "./FinderShell";
import {
  type FinderItem,
  type FinderKind,
  type FinderSort,
  type FinderSortKey,
  formatBytes,
  formatModified,
  kindLabel,
  sortFinderItems,
} from "./finderModel";

const KIND_ICONS: Record<FinderKind, ReactNode> = {
  folder: <FolderFilled />,
  image: <FileImageOutlined />,
  video: <PlayCircleOutlined />,
  audio: <AudioOutlined />,
  pdf: <FilePdfOutlined />,
  text: <FileTextOutlined />,
  code: <CodeOutlined />,
  archive: <FileZipOutlined />,
  sheet: <FileExcelOutlined />,
  doc: <FileWordOutlined />,
  file: <FileOutlined />,
};

export function FinderKindIcon({ kind }: { kind: FinderKind }) {
  return (
    <span className={`finder-kind-icon is-${kind}`} aria-hidden="true">
      {KIND_ICONS[kind]}
    </span>
  );
}

const SORT_COLUMNS: { key: FinderSortKey; label: string }[] = [
  { key: "name", label: t("名称") },
  { key: "modified", label: t("修改日期") },
  { key: "size", label: t("大小") },
  { key: "kind", label: t("种类") },
];

function isTouchDevice() {
  return (
    typeof window !== "undefined" &&
    Boolean(window.matchMedia?.("(pointer: coarse)").matches)
  );
}

export type FinderItemsProps = {
  items: FinderItem[];
  view: FinderView;
  loading?: boolean;
  empty?: ReactNode;
  selectedKey: string | null;
  onSelect: (key: string | null) => void;
  /** Double click (or tap on touch screens): open folder / preview file. */
  onOpen: (key: string) => void;
  backgroundMenu?: MenuProps["items"];
  menuItems: (key: string) => MenuProps["items"];
};

export function FinderItems({
  items,
  view,
  loading,
  empty,
  selectedKey,
  onSelect,
  onOpen,
  menuItems,
  backgroundMenu,
}: FinderItemsProps) {
  const [sort, setSort] = useState<FinderSort>({ key: "name", order: "asc" });
  const [sheetKey, setSheetKey] = useState<string | null>(null);
  const menu = useActionMenu<string | null>();
  const [propertyKey, setPropertyKey] = useState<string | null>(null);
  const property =
    propertyKey === null
      ? undefined
      : items.find((item) => item.key === propertyKey);
  function actions(key: string) {
    const list = menuItems(key) ?? [];
    return [
      ...list,
      ...(list.length ? [{ type: "divider" as const }] : []),
      {
        key: "properties",
        label: t("属性"),
        onClick: () => setPropertyKey(key),
      },
    ];
  }
  const sorted = useMemo(() => sortFinderItems(items, sort), [items, sort]);
  const sheetItem = items.find((item) => item.key === sheetKey);

  const activate = (item: FinderItem) => {
    onSelect(item.key);
    // Touch screens have no double click: a tap opens, like iOS Files.
    if (isTouchDevice()) onOpen(item.key);
  };

  const openMenu = (event: MouseEvent, item: FinderItem) => {
    event.stopPropagation();
    onSelect(item.key);
    if (isTouchDevice()) {
      setSheetKey(item.key);
    } else {
      const rect = event.currentTarget.getBoundingClientRect();
      menu.open({ key: item.key, x: rect.left, y: rect.bottom });
    }
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (
      event.defaultPrevented ||
      !event.currentTarget.contains(event.target as Node)
    )
      return;
    if (
      event.key === "ContextMenu" ||
      (event.shiftKey && event.key === "F10")
    ) {
      event.preventDefault();
      const rect = (
        event.currentTarget.querySelector(".is-selected") ?? event.currentTarget
      ).getBoundingClientRect();
      menu.open({ key: selectedKey, x: rect.left + 8, y: rect.top + 8 });
      return;
    }
    if ((event.target as Element).closest("button")) return;
    const index = sorted.findIndex((item) => item.key === selectedKey);
    if (event.key === "Enter" && selectedKey) {
      event.preventDefault();
      onOpen(selectedKey);
    } else if (event.key === "Escape") {
      onSelect(null);
    } else if (
      ["ArrowDown", "ArrowRight", "ArrowUp", "ArrowLeft"].includes(event.key)
    ) {
      event.preventDefault();
      const step =
        event.key === "ArrowDown" || event.key === "ArrowRight" ? 1 : -1;
      const next =
        sorted[Math.min(sorted.length - 1, Math.max(0, index + step))];
      if (next) onSelect(next.key);
    }
  };

  const moreButton = (item: FinderItem) => (
    <button
      type="button"
      className="finder-item-more"
      aria-label={t("更多操作：{0}", item.name)}
      onClick={(event) => openMenu(event, item)}
      onDoubleClick={(event) => event.stopPropagation()}
    >
      <MoreOutlined />
    </button>
  );

  const badge = (item: FinderItem) =>
    item.badge ? (
      <span className={`finder-badge is-${item.badge.tone}`}>
        {item.badge.label}
      </span>
    ) : null;

  let content: ReactNode;
  if (sorted.length === 0) {
    content = loading ? null : (
      <div className="finder-empty">
        {empty ?? (
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={t("空文件夹")}
          />
        )}
      </div>
    );
  } else if (view === "grid") {
    content = (
      <div className="finder-grid">
        {sorted.map((item) => (
          // biome-ignore lint/a11y/useKeyWithClickEvents: arrow keys and Enter are handled by the container
          <div
            key={item.key}
            data-finder-key={item.key}
            className={`finder-tile${item.key === selectedKey ? " is-selected" : ""}${item.muted ? " is-muted" : ""}`}
            title={item.name}
            onClick={(event) => {
              event.stopPropagation();
              activate(item);
            }}
            onDoubleClick={() => onOpen(item.key)}
          >
            <span className="finder-tile-icon">
              <FinderKindIcon kind={item.kind} />
              {item.badge ? (
                <span
                  className={`finder-tile-dot is-${item.badge.tone}`}
                  title={item.badge.label}
                />
              ) : null}
            </span>
            <span className="finder-tile-name">{item.name}</span>
            {moreButton(item)}
          </div>
        ))}
      </div>
    );
  } else {
    content = (
      <div className="finder-list">
        <div className="finder-list-row finder-list-head">
          {SORT_COLUMNS.map((column) => (
            <button
              key={column.key}
              type="button"
              className={`finder-list-cell is-${column.key}${sort.key === column.key ? " is-sorted" : ""}`}
              onClick={() =>
                setSort((current) => ({
                  key: column.key,
                  order:
                    current.key === column.key && current.order === "asc"
                      ? "desc"
                      : "asc",
                }))
              }
            >
              {column.label}
              {sort.key === column.key ? (
                sort.order === "asc" ? (
                  <CaretUpOutlined />
                ) : (
                  <CaretDownOutlined />
                )
              ) : null}
            </button>
          ))}
          <span className="finder-list-cell is-actions" />
        </div>
        {sorted.map((item) => (
          // biome-ignore lint/a11y/useKeyWithClickEvents: arrow keys and Enter are handled by the container
          <div
            key={item.key}
            data-finder-key={item.key}
            className={`finder-list-row${item.key === selectedKey ? " is-selected" : ""}${item.muted ? " is-muted" : ""}`}
            onClick={(event) => {
              event.stopPropagation();
              activate(item);
            }}
            onDoubleClick={() => onOpen(item.key)}
          >
            <span className="finder-list-cell is-name" title={item.name}>
              <FinderKindIcon kind={item.kind} />
              <span className="finder-list-text">
                <span className="finder-list-name">{item.name}</span>
                <span className="finder-list-sub">
                  {item.kind === "folder"
                    ? kindLabel(item)
                    : `${formatBytes(item.sizeBytes)} · ${formatModified(item.modifiedAt)}`}
                </span>
              </span>
              {badge(item)}
            </span>
            <span className="finder-list-cell is-modified">
              {formatModified(item.modifiedAt)}
            </span>
            <span className="finder-list-cell is-size">
              {item.kind === "folder" ? "--" : formatBytes(item.sizeBytes)}
            </span>
            <span className="finder-list-cell is-kind">{kindLabel(item)}</span>
            <span className="finder-list-cell is-actions">
              {moreButton(item)}
            </span>
          </div>
        ))}
      </div>
    );
  }

  return (
    <div
      className="finder-items"
      // biome-ignore lint/a11y/noNoninteractiveTabindex: the scrollable item area takes focus for arrow-key navigation
      tabIndex={0}
      onKeyDown={handleKeyDown}
      aria-busy={Boolean(loading)}
      onContextMenu={(event) => {
        if (!event.currentTarget.contains(event.target as Node)) return;
        const key =
          (event.target as Element).closest<HTMLElement>("[data-finder-key]")
            ?.dataset.finderKey ?? null;
        if (!key && !backgroundMenu?.length) return;
        event.preventDefault();
        onSelect(key);
        menu.open({ key, x: event.clientX, y: event.clientY });
      }}
      onClick={(event) => {
        if (event.currentTarget.contains(event.target as Node)) onSelect(null);
      }}
    >
      {menu.anchor &&
        menu.popup(
          menu.anchor.key === null ? backgroundMenu : actions(menu.anchor.key),
        )}
      <Modal
        title={t("属性")}
        open={Boolean(property)}
        onCancel={() => setPropertyKey(null)}
        footer={null}
        width={420}
      >
        {property && (
          <Descriptions
            column={1}
            size="small"
            items={[
              { key: "name", label: t("名称"), children: property.name },
              { key: "kind", label: t("种类"), children: kindLabel(property) },
              ...(property.kind !== "folder"
                ? [
                    {
                      key: "size",
                      label: t("大小"),
                      children: formatBytes(property.sizeBytes),
                    },
                  ]
                : []),
              {
                key: "modified",
                label: t("修改日期"),
                children: formatModified(property.modifiedAt),
              },
            ]}
          />
        )}
      </Modal>
      <Spin
        delay={160}
        spinning={Boolean(loading)}
        className="finder-items-spin"
      >
        {content}
      </Spin>
      <Drawer
        open={Boolean(sheetItem)}
        placement="bottom"
        height="auto"
        title={
          sheetItem ? (
            <span className="finder-sheet-title">
              <FinderKindIcon kind={sheetItem.kind} />
              <span>{sheetItem.name}</span>
            </span>
          ) : null
        }
        className="finder-action-sheet"
        onClose={() => setSheetKey(null)}
      >
        {sheetItem ? (
          <Menu
            selectable={false}
            items={actions(sheetItem.key)}
            onClick={() => setSheetKey(null)}
          />
        ) : null}
      </Drawer>
    </div>
  );
}

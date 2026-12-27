import { useQuery } from "@tanstack/react-query";
import type { FilterValue, SorterResult } from "antd/es/table/interface";
import { copyText } from "../../utils/copyText";
import { reportError } from "../../utils/diagnostics";
import { ResizableHeader, WidthEditor, useColumnWidths } from "./ColumnResize";
import type { TablePageSource } from "./tablePages";
import { selectTableRows } from "./tableResults";
import { widthPreference } from "./tableWidths";
import { useTableDownload } from "./useTableDownload";
import "./DataTable.css";
import {
  CheckOutlined,
  CopyOutlined,
  FileExcelOutlined,
  MoreOutlined,
  SettingOutlined,
  TableOutlined,
} from "@ant-design/icons";
import { Button, Drawer, Grid, type MenuProps, Table, message } from "antd";
import type { TableProps } from "antd";
import type { ColumnsType } from "antd/es/table";
import {
  Children,
  type ReactElement,
  type ReactNode,
  isValidElement,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { t } from "../../i18n";
import { useAuthStore } from "../../stores/auth";
import type { ExportFormat } from "../../utils/tableExport/workbook";
import { standardTablePaginationProps } from "./StandardTablePagination";
import { columnKey, configureColumns } from "./tableColumns";
import { useActionMenu } from "./useActionMenu";

type ActionElementProps = {
  children?: ReactNode;
  href?: string;
  onClick?: unknown;
};

function componentName(element: ReactElement<ActionElementProps>) {
  const { type } = element;
  if (typeof type === "string") {
    return type;
  }
  if (typeof type === "function") {
    const component = type as { displayName?: string; name?: string };
    return component.displayName ?? component.name ?? "";
  }
  if (typeof type === "object" && type) {
    const component = type as {
      displayName?: string;
      render?: { displayName?: string; name?: string };
    };
    return (
      component.displayName ??
      component.render?.displayName ??
      component.render?.name ??
      ""
    );
  }
  return "";
}

function countTableActions(node: ReactNode): number {
  return Children.toArray(node).reduce<number>((count, child) => {
    if (!isValidElement<ActionElementProps>(child)) {
      return count + 1;
    }

    const name = componentName(child);
    const isInteractive =
      name === "button" ||
      name === "a" ||
      name.includes("Button") ||
      Boolean(child.props.href) ||
      typeof child.props.onClick === "function";
    if (isInteractive) {
      return count + 1;
    }

    const nestedActions = countTableActions(child.props.children);
    return count + Math.max(nestedActions, 1);
  }, 0);
}

function ResponsiveTableActions({
  children,
  isMobile,
  onOpenMobileActions,
}: {
  children: ReactNode;
  isMobile: boolean;
  onOpenMobileActions: (actions: ReactNode) => void;
}) {
  if (countTableActions(children) < 2) {
    return <div className="responsive-table-actions-single">{children}</div>;
  }

  if (isMobile) {
    return (
      <div className="responsive-table-actions">
        <Button
          className="responsive-table-actions-trigger"
          type="text"
          size="small"
          icon={<MoreOutlined />}
          aria-label={t("更多操作")}
          title={t("更多操作")}
          onPointerDown={(event) => event.stopPropagation()}
          onPointerUp={(event) => {
            event.stopPropagation();
            if (event.pointerType !== "mouse") {
              onOpenMobileActions(children);
            }
          }}
          onClick={(event) => {
            event.stopPropagation();
            onOpenMobileActions(children);
          }}
        />
      </div>
    );
  }

  return (
    <div className="responsive-table-actions">
      <div className="responsive-table-actions-desktop">{children}</div>
    </div>
  );
}

function isActionColumn<T extends object>(
  column: NonNullable<ColumnsType<T>>[number],
) {
  if (String(column.key ?? "") === "actions") {
    return true;
  }
  // Titles are translated; match the source text as well as the current language.
  if (typeof column.title !== "string") {
    return false;
  }
  const title = column.title.trim();
  return title === t("操作") || title === "操作";
}

function responsiveColumns<T extends object>(
  columns: ColumnsType<T> | undefined,
  isMobile: boolean,
  onOpenMobileActions: (actions: ReactNode) => void,
): ColumnsType<T> | undefined {
  return columns?.map((column) => {
    if ("children" in column && column.children) {
      return {
        ...column,
        children:
          responsiveColumns(column.children, isMobile, onOpenMobileActions) ??
          [],
      };
    }
    if (!isActionColumn(column) || !column.render) {
      return column;
    }

    const render = column.render;
    return {
      ...column,
      align: isMobile ? "center" : column.align,
      className: [column.className, "responsive-action-column"]
        .filter(Boolean)
        .join(" "),
      width: isMobile ? 84 : column.width,
      render: (value, record, index) => (
        <ResponsiveTableActions
          isMobile={isMobile}
          onOpenMobileActions={onOpenMobileActions}
        >
          {render(value, record, index) as ReactNode}
        </ResponsiveTableActions>
      ),
    };
  });
}

export function DataTable<T extends object>({
  className,
  columns,
  pagination,
  scroll,
  exportPermission,
  layoutId,
  onExport,
  onExportAll,
  exportSelection,
  pageSource,
  allRecords,
  size = "small",
  ...tableProps
}: TableProps<T> & {
  layoutId?: string;
  pageSource?: TablePageSource<T>;
  allRecords?: readonly T[];
  exportSelection?: (
    format: ExportFormat,
    records: readonly T[],
    fields: ColumnsType<T>,
  ) => Promise<unknown>;
  onExportAll?: (format: ExportFormat) => Promise<unknown>;
  exportPermission?: string;
  onExport?: (format: ExportFormat) => Promise<unknown>;
}) {
  const screens = Grid.useBreakpoint();
  const isMobile = !screens.md;
  const [mobileActions, setMobileActions] = useState<ReactNode>(null);
  const exportAbort = useRef<AbortController>();
  useEffect(() => () => exportAbort.current?.abort(), []);
  const menu = useActionMenu<string>();
  const [choosingColumns, setChoosingColumns] = useState(false);
  const openMenu = (x: number, y: number, columns = false, text = "") => {
    setChoosingColumns(columns);
    menu.open({ key: text, x, y });
  };
  const allowed = useAuthStore((state) =>
    state.hasPermission(exportPermission),
  );
  const [exporting, setExporting] = useState(false);
  const [hidden, setHidden] = useState<string[]>([]);
  const tableId = layoutId ?? String(pageSource?.key?.[0] ?? "");
  // A mounted table can remain open in an inactive workspace tab.
  const route = useRef(window.location.pathname).current;
  const preference = widthPreference(
    route,
    tableId,
    columns?.map(columnKey) ?? [],
  );
  const { widths, save } = useColumnWidths(preference, !!columns?.length);
  const [roomy, setRoomy] = useState(false);
  const download = useTableDownload<T>();
  const [filters, setFilters] = useState<Record<string, FilterValue | null>>(
    {},
  );
  const [sort, setSort] = useState<SorterResult<T> | SorterResult<T>[]>();
  const [localPage, setLocalPage] = useState(1);
  const [localSize, setLocalSize] = useState<number>();
  const hasColumnFilters = Object.values(filters).some(
    (value) => value?.length,
  );
  const sorted = (Array.isArray(sort) ? sort : [sort]).some(
    (item) => item?.order,
  );
  const expanded = Boolean(pageSource && (sorted || hasColumnFilters));
  const resultQuery = useQuery({
    queryKey: pageSource?.key ?? ["local-table-rows"],
    queryFn: ({ signal }) =>
      pageSource?.load(false, signal) ?? Promise.resolve([]),
    enabled: expanded,
    retry: false,
    staleTime: 30_000,
  });
  useEffect(() => {
    if (expanded && resultQuery.error) reportError(resultQuery.error);
  }, [expanded, resultQuery.error]);
  const local = !onExport;
  const configured = useMemo(
    () =>
      responsiveColumns(
        columns && configureColumns(columns, hidden, widths, local),
        isMobile,
        setMobileActions,
      ),
    [columns, hidden, widths, local, isMobile],
  );
  const sized = !!Object.keys(widths).length;
  const fullWidth = configured?.reduce(
    (total, col) => total + (typeof col.width === "number" ? col.width : 140),
    tableProps.rowSelection ? 48 : 0,
  );
  const busy = Boolean(
    typeof tableProps.loading === "object"
      ? tableProps.loading.spinning
      : tableProps.loading,
  );
  const available = (columns ?? []).filter(
    (column, index) =>
      !column.hidden &&
      !hidden.includes(columnKey(column, index)) &&
      !isActionColumn(column) &&
      typeof column.title === "string" &&
      (!column.responsive || column.responsive.some((size) => screens[size])),
  );
  const transformed = (rows: readonly T[], all = false) =>
    selectTableRows(rows, configured ?? [], all ? {} : filters, sort);
  const isFiltered = Boolean(
    pageSource?.filtered || hasColumnFilters || allRecords,
  );
  async function exportRows(
    format: ExportFormat,
    scope: "page" | "query" | "all",
  ) {
    if (!allowed || exportAbort.current) return;
    const controller = new AbortController();
    exportAbort.current = controller;
    setExporting(true);
    try {
      const dedicated = scope === "all" ? (onExportAll ?? onExport) : onExport;
      if (scope !== "page" && dedicated && !hasColumnFilters) {
        await dedicated(format);
        return;
      }
      let records: readonly T[] = tableProps.dataSource ?? [];
      if (scope === "page") {
        if (expanded || !pageSource) {
          records = transformed(expanded ? (resultQuery.data ?? []) : records);
          if (pagination !== false) {
            const size =
              pagination?.pageSize ??
              localSize ??
              pagination?.defaultPageSize ??
              10;
            const page = Math.min(
              pagination?.current ?? localPage,
              Math.max(1, Math.ceil(records.length / size)),
            );
            records = records.slice((page - 1) * size, page * size);
          }
        }
      } else {
        records = pageSource
          ? await pageSource.load(scope === "all", controller.signal)
          : scope === "all"
            ? (allRecords ?? records)
            : records;
        records = transformed(records, scope === "all");
      }
      if (!records.length || !available.length) {
        message.info(t("暂无可导出的数据"));
        return;
      }
      if (exportSelection) await exportSelection(format, records, available);
      else await download.save(records, available, format);
    } catch (error) {
      if (!controller.signal.aborted) reportError(error);
    } finally {
      exportAbort.current = undefined;
      if (!controller.signal.aborted) setExporting(false);
    }
  }
  function items(): MenuProps["items"] {
    const choices = (columns ?? [])
      .map((column, index) => ({ column, key: columnKey(column, index) }))
      .filter(
        ({ column }) =>
          typeof column.title === "string" &&
          !column.hidden &&
          !isActionColumn(column),
      );
    const visible = choices.filter(({ key }) => !hidden.includes(key)).length;
    if (choosingColumns)
      return choices.map(({ column, key }) => ({
        key: `column-${key}`,
        label: column.title as string,
        icon: hidden.includes(key) ? null : <CheckOutlined aria-hidden />,
        disabled: !hidden.includes(key) && visible <= 1,
        onClick: () =>
          setHidden((old) =>
            old.includes(key)
              ? old.filter((item) => item !== key)
              : [...old, key],
          ),
      }));
    const selection = menu.anchor?.key;
    return [
      ...(selection
        ? [
            {
              key: "copy-selection",
              label: t("复制"),
              icon: <CopyOutlined />,
              onClick: () => void copyText(selection),
            },
          ]
        : []),
      ...(allowed
        ? [
            {
              key: "xlsx-page",
              label: t("导出本页 Excel"),
              icon: <FileExcelOutlined />,
              disabled: busy || exporting || (expanded && !resultQuery.data),
              onClick: () => void exportRows("xlsx", "page"),
            },
            {
              key: "xlsx-query",
              label: isFiltered
                ? t("导出筛选结果全部页 Excel")
                : t("导出全部页 Excel"),
              icon: <FileExcelOutlined />,
              disabled: busy || exporting,
              onClick: () => void exportRows("xlsx", "query"),
            },
            ...(isFiltered
              ? [
                  {
                    key: "xlsx-all",
                    label: t("导出全部数据 Excel"),
                    icon: <FileExcelOutlined />,
                    disabled: busy || exporting,
                    onClick: () => void exportRows("xlsx", "all"),
                  },
                ]
              : []),
            {
              key: "csv-page",
              label: t("导出本页 CSV"),
              disabled: busy || exporting,
              onClick: () => void exportRows("csv", "page"),
            },
            {
              key: "csv",
              label: t("导出查询结果 CSV"),
              disabled: busy || exporting,
              onClick: () => void exportRows("csv", "query"),
            },
          ]
        : []),
      ...(choices.length
        ? [
            {
              key: "columns",
              label: t("显示列"),
              icon: <TableOutlined />,
              onClick: () => setChoosingColumns(true),
            },
          ]
        : []),
      {
        key: "density",
        label: roomy ? t("紧凑行距") : t("宽松行距"),
        onClick: () => setRoomy(!roomy),
      },
      {
        key: "reset",
        label: t("重置表格布局"),
        disabled: !roomy && !hidden.length && !Object.keys(widths).length,
        onClick: () => {
          save(null);
          setHidden([]);
          setRoomy(false);
        },
      },
    ];
  }
  const resolvedPagination =
    pagination === false
      ? false
      : {
          ...standardTablePaginationProps,
          position: ["bottomRight" as const],
          ...pagination,
          ...(expanded ? { total: undefined } : {}),
        };

  return (
    <>
      <div
        className="data-table-shell"
        aria-busy={busy || exporting || (expanded && resultQuery.isFetching)}
        onKeyDown={(event) => {
          if (
            event.key !== "ContextMenu" &&
            !(event.shiftKey && event.key === "F10")
          )
            return;
          if (
            event.defaultPrevented ||
            !event.currentTarget.contains(event.target as Node) ||
            (event.target as Element).closest(
              "input,textarea,[contenteditable=true]",
            )
          )
            return;
          event.preventDefault();
          const rect = (event.target as Element).getBoundingClientRect();
          openMenu(rect.left, rect.bottom);
        }}
        onContextMenu={(event) => {
          if (
            !event.currentTarget.contains(event.target as Node) ||
            event.defaultPrevented ||
            (event.target as Element).closest(
              "input,textarea,[contenteditable=true]",
            )
          )
            return;
          event.preventDefault();
          // Opening the dropdown changes focus, so capture the text now.
          const selection = window.getSelection();
          const cell = (event.target as Element).closest("td,th");
          const text =
            selection &&
            !selection.isCollapsed &&
            selection.anchorNode &&
            selection.focusNode &&
            event.currentTarget.contains(selection.anchorNode) &&
            event.currentTarget.contains(selection.focusNode) &&
            (!cell || selection.containsNode(cell, true))
              ? selection.toString()
              : "";
          openMenu(event.clientX, event.clientY, false, text);
        }}
      >
        <div className="table-view-actions">
          <Button
            type="text"
            size="small"
            icon={<TableOutlined />}
            title={t("显示列")}
            aria-label={t("显示列")}
            data-shortcut-action="table-columns"
            aria-haspopup="menu"
            onClick={(event) => {
              const rect = event.currentTarget.getBoundingClientRect();
              openMenu(rect.left, rect.bottom, true);
            }}
          />
          <Button
            type="text"
            size="small"
            loading={exporting}
            icon={<SettingOutlined />}
            title={t("表格选项")}
            aria-label={t("表格选项")}
            data-shortcut-action="table-options"
            aria-haspopup="menu"
            onClick={(event) => {
              const rect = event.currentTarget.getBoundingClientRect();
              openMenu(rect.left, rect.bottom);
            }}
          />
        </div>
        {menu.anchor &&
          menu.popup(
            items(),
            (key) => key === "columns" || key.startsWith("column-"),
          )}
        <WidthEditor.Provider value={save}>
          <Table<T>
            className={["professional-data-table", className]
              .filter(Boolean)
              .join(" ")}
            size={roomy ? "large" : size}
            rowKey="id"
            pagination={resolvedPagination}
            scroll={{
              x: "max-content",
              ...scroll,
              ...(sized ? { x: fullWidth } : {}),
            }}
            columns={configured}
            {...tableProps}
            components={{
              ...tableProps.components,
              header: {
                cell: ResizableHeader,
                ...tableProps.components?.header,
              },
            }}
            tableLayout={sized ? "fixed" : tableProps.tableLayout}
            dataSource={
              expanded ? (resultQuery.data ?? []) : tableProps.dataSource
            }
            onChange={(next, filters, sorter, extra) => {
              setLocalPage(next.current ?? 1);
              setLocalSize(next.pageSize);
              setFilters(filters);
              setSort(sorter);
              tableProps.onChange?.(next, filters, sorter, extra);
            }}
            loading={{
              ...(typeof tableProps.loading === "object"
                ? tableProps.loading
                : {}),
              spinning: busy || (expanded && resultQuery.isFetching),
              delay: 150,
            }}
          />
        </WidthEditor.Provider>
      </div>
      {download.staging}
      <Drawer
        title={t("更多操作")}
        open={isMobile && mobileActions !== null}
        placement="bottom"
        height="auto"
        rootClassName="responsive-table-actions-drawer-root"
        className="responsive-table-actions-drawer"
        onClose={() => setMobileActions(null)}
      >
        <div
          className="responsive-table-actions-menu"
          role="presentation"
          onKeyDown={(event) => {
            if (event.key === "Escape") setMobileActions(null);
          }}
          onClick={(event) => {
            // A separate dialog needs the focus trap and mask to be released.
            // Keep inline menus and confirmations mounted for their next click.
            if (
              event.target instanceof Element &&
              event.target.closest('[aria-haspopup="dialog"]:not(:disabled)')
            ) {
              setMobileActions(null);
            }
          }}
        >
          {mobileActions}
        </div>
      </Drawer>
    </>
  );
}

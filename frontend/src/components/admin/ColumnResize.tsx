import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  type ComponentPropsWithoutRef,
  createContext,
  forwardRef,
  useCallback,
  useContext,
} from "react";
import { fetchPreference, savePreference } from "../../api/preferences";
import { t } from "../../i18n";
import { useAuthStore } from "../../stores/auth";
import { reportError } from "../../utils/diagnostics";
import {
  type Widths,
  boundedWidth,
  cacheWidths,
  readWidths,
  resizePair,
  widthCacheKey,
} from "./tableWidths";

const empty: Widths = {};
export const WidthEditor = createContext<(widths: Widths | null) => void>(
  () => {},
);
export function useColumnWidths(key: string, enabled: boolean) {
  const pid = useAuthStore((s) => s.user?.pid);
  const cache = useQueryClient();
  const queryKey = ["table-widths", pid, key];
  const localKey = pid ? widthCacheKey(pid, key) : "";
  const record = useQuery({
    queryKey,
    enabled: enabled && !!pid,
    initialData: () => (localKey ? readWidths(localKey)?.widths : undefined),
    initialDataUpdatedAt: 0,
    staleTime: 60000,
    queryFn: async ({ signal }) => {
      const local = readWidths(localKey);
      // A refresh immediately after pointerup can cancel the previous PUT.
      // Replay only the last edit made by this account on this device.
      const remote = local?.pending
        ? await savePreference(key, local.widths)
        : await fetchPreference<Widths>(key);
      if (
        local &&
        !local.pending &&
        (!remote.value ||
          (local.updatedAt &&
            remote.updated_at &&
            Date.parse(local.updatedAt) > Date.parse(remote.updated_at)))
      ) {
        return local.widths;
      }
      const widths = remote.value ?? empty;
      if (!signal.aborted)
        cacheWidths(localKey, {
          widths,
          pending: false,
          updatedAt: remote.updated_at ?? undefined,
        });
      return widths;
    },
  });
  const { mutate } = useMutation({
    scope: { id: queryKey.join(":") },
    mutationFn: ({
      widths,
      accountKey,
    }: { widths: Widths; accountKey: string; storage: string }) =>
      savePreference(accountKey, widths),
    onSuccess: (result, { widths, storage }) => {
      const pending = readWidths(storage);
      if (
        pending?.pending &&
        JSON.stringify(pending.widths) === JSON.stringify(widths)
      ) {
        cacheWidths(storage, {
          widths,
          pending: false,
          updatedAt: result.updated_at ?? undefined,
        });
      }
    },
    onError: (error) => reportError(t("保存列宽失败"), error),
  });
  const save = useCallback(
    (patch: Widths | null) => {
      const id = ["table-widths", pid, key];
      void cache.cancelQueries({ queryKey: id });
      const prev = cache.getQueryData<Widths>(id);
      const next = patch ? { ...prev, ...patch } : {};
      cache.setQueryData(id, next);
      if (pid) {
        const storage = widthCacheKey(pid, key);
        cacheWidths(storage, { widths: next, pending: true });
        mutate({ widths: next, accountKey: key, storage });
      }
    },
    [cache, pid, key, mutate],
  );
  return { widths: record.data ?? empty, save };
}

function capture(button: HTMLButtonElement) {
  const th = button.closest("th");
  const row = th?.parentElement;
  const key = th?.dataset.widthKey;
  if (!row || !key) return;
  const cells = Array.from(
    row.querySelectorAll<HTMLElement>(":scope > th[data-width-key]"),
  );
  const widths = Object.fromEntries(
    cells.map((cell) => [
      cell.dataset.widthKey as string,
      boundedWidth(cell.getBoundingClientRect().width),
    ]),
  );
  const next = cells[cells.indexOf(th) + 1]?.dataset.widthKey;
  return { widths, key, next };
}

export const ResizableHeader = forwardRef<
  HTMLTableCellElement,
  ComponentPropsWithoutRef<"th"> & {
    "data-width-key"?: string;
    "data-width-title"?: string;
  }
>(function ResizableHeader({ children, ...props }, ref) {
  const save = useContext(WidthEditor);
  const label = props["data-width-title"];
  return (
    <th {...props} ref={ref}>
      {children}
      {label && (
        <button
          type="button"
          className="table-column-grip"
          aria-label={t("调整列宽：{0}", label)}
          onClick={(e) => {
            e.stopPropagation();
            e.preventDefault();
          }}
          onDoubleClick={(e) => {
            e.stopPropagation();
            const cell = e.currentTarget.closest("th");
            const info = capture(e.currentTarget);
            if (!cell || !info) return;
            const table = cell.closest(".ant-table");
            const col = cell.cellIndex;
            const samples = Array.from(
              table?.querySelectorAll<HTMLTableRowElement>(
                ".ant-table-tbody > tr.ant-table-row",
              ) ?? [],
            ).slice(0, 100);
            const probe = document.createElement("canvas").getContext("2d");
            if (!probe) return;
            probe.font = getComputedStyle(cell).font;
            const desired = Math.max(
              probe.measureText(label).width + 84,
              ...samples.map(
                (row) =>
                  probe.measureText(row.cells[col]?.textContent ?? "").width +
                  32,
              ),
            );
            save(
              resizePair(
                info.widths,
                info.key,
                info.next,
                Math.min(720, desired) - info.widths[info.key],
              ),
            );
          }}
          onPointerDown={(e) => {
            if (e.button !== 0 || !e.isPrimary) return;
            e.stopPropagation();
            e.preventDefault();
            const handle = e.currentTarget;
            const info = capture(handle);
            if (!info) return;
            const start = e.clientX;
            handle.setPointerCapture(e.pointerId);
            handle.classList.add("dragging");
            const delta = (x: number) =>
              boundedWidth(info.widths[info.key] + x - start) -
              info.widths[info.key];
            handle.onpointermove = (move) => {
              handle.style.transform = `translateX(${delta(move.clientX)}px)`;
            };
            handle.onpointerup = (end) => {
              if (Math.abs(end.clientX - start) > 1)
                save(
                  resizePair(
                    info.widths,
                    info.key,
                    info.next,
                    delta(end.clientX),
                  ),
                );
            };
            handle.onlostpointercapture = () => {
              handle.style.transform = "";
              handle.classList.remove("dragging");
              handle.onpointermove =
                handle.onpointerup =
                handle.onlostpointercapture =
                  null;
            };
          }}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
            e.preventDefault();
            const info = capture(e.currentTarget);
            if (info)
              save(
                resizePair(
                  info.widths,
                  info.key,
                  info.next,
                  (e.key === "ArrowRight" ? 1 : -1) * (e.shiftKey ? 24 : 4),
                ),
              );
          }}
        />
      )}
    </th>
  );
});

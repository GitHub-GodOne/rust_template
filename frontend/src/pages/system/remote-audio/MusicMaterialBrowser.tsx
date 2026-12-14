import {
  DatabaseOutlined,
  FolderOpenOutlined,
  ReloadOutlined,
} from "@ant-design/icons";
import { useQuery } from "@tanstack/react-query";
import { Alert, Button, Checkbox, Empty, Spin, Tag } from "antd";
import { useState } from "react";
import {
  type MusicTrack,
  type RadioMaterial,
  fetchMusicMaterialLocations,
  fetchMusicMaterials,
} from "../../../api/admin/musicRadio";
import { fetchUploadBrowser } from "../../../api/admin/uploads";
import { StandardTablePagination } from "../../../components/admin/StandardTablePagination";
import { FinderKindIcon } from "../../../components/admin/finder/FinderItems";
import {
  FinderShell,
  FinderSidebarItem,
  FinderSidebarSection,
} from "../../../components/admin/finder/FinderShell";
import {
  formatBytes,
  formatModified,
  parentPathOf,
} from "../../../components/admin/finder/finderModel";
import {
  useFinderHistory,
  useFinderView,
} from "../../../components/admin/finder/useFinderHistory";
import { t } from "../../../i18n";

type Location = { bucket: number; prefix: string };

export function MusicMaterialBrowser({
  tracks,
  selected,
  onToggle,
  busy,
}: {
  tracks: MusicTrack[];
  selected: ReadonlyMap<number, RadioMaterial>;
  onToggle: (item: RadioMaterial, checked: boolean) => void;
  busy: boolean;
}) {
  const locations = useQuery({
    queryKey: ["music-radio-material-locations"],
    queryFn: fetchMusicMaterialLocations,
  });
  const [location, setLocation] = useState<Location>();
  const [keyword, setKeyword] = useState("");
  const [page, setPage] = useState(1);
  const [view, setView] = useFinderView("music-materials", "list");
  const buckets = locations.data ?? [];
  const bucket =
    buckets.find((item) => item.id === location?.bucket) ?? buckets[0];
  const prefix =
    bucket?.id === location?.bucket ? (location?.prefix ?? "") : "";
  const selectedBucket = bucket?.id ?? 0;
  const folder = useQuery({
    queryKey: ["music-radio-material-folders", selectedBucket, prefix],
    queryFn: () =>
      fetchUploadBrowser({ storage_bucket_id: selectedBucket, prefix }),
    enabled: Boolean(bucket),
  });
  const materials = useQuery({
    queryKey: ["music-radio-materials", selectedBucket, prefix, keyword, page],
    queryFn: () => fetchMusicMaterials(keyword, page, selectedBucket, prefix),
    enabled: Boolean(bucket),
  });
  const navigate = (next: Location) => {
    setLocation(next);
    setPage(1);
    setKeyword("");
  };
  const history = useFinderHistory(`:${selectedBucket}:${prefix}`, (entry) => {
    const [, id, ...parts] = entry.split(":");
    if (Number(id) > 0)
      navigate({ bucket: Number(id), prefix: parts.join(":") });
  });
  const go = (path: string) => {
    if (bucket) navigate({ bucket: bucket.id, prefix: path });
  };
  const crumbs = prefix
    .split("/")
    .filter(Boolean)
    .map((label, index, parts) => ({
      label,
      key: `${parts.slice(0, index + 1).join("/")}/`,
    }));
  const folders = keyword ? [] : (folder.data?.prefixes ?? []);
  const items = materials.data?.items ?? [];
  const error = locations.error ?? folder.error ?? materials.error;
  const loading =
    locations.isPending ||
    (Boolean(bucket) && (folder.isPending || materials.isPending));
  const refresh = () => {
    void locations.refetch();
    if (bucket) {
      void folder.refetch();
      void materials.refetch();
    }
  };

  return (
    <FinderShell
      label={t("素材库")}
      rootLabel={bucket?.name ?? t("素材库")}
      crumbs={crumbs}
      onCrumbClick={(value) => go(value ?? "")}
      nav={{
        canBack: history.canBack,
        canForward: history.canForward,
        canUp: Boolean(prefix),
        onBack: history.back,
        onForward: history.forward,
        onUp: () => {
          const parent = parentPathOf(prefix);
          go(parent ? `${parent}/` : "");
        },
      }}
      view={view}
      onViewChange={setView}
      search={{
        value: keyword,
        placeholder: t("搜索音乐素材"),
        onChange: (value) => {
          setKeyword(value);
          setPage(1);
        },
      }}
      actions={
        <Button
          type="text"
          size="small"
          aria-label={t("刷新")}
          icon={<ReloadOutlined />}
          onClick={refresh}
        />
      }
      sidebar={
        <>
          <FinderSidebarSection title={t("桶")}>
            {buckets.map((item) => (
              <FinderSidebarItem
                key={item.id}
                icon={<DatabaseOutlined />}
                label={item.name}
                hint={item.profile_name}
                active={item.id === selectedBucket}
                onClick={() => navigate({ bucket: item.id, prefix: "" })}
              />
            ))}
          </FinderSidebarSection>
          {!!folders.length && (
            <FinderSidebarSection title={t("文件夹")}>
              {folders.map((item) => (
                <FinderSidebarItem
                  key={item.prefix}
                  icon={<FolderOpenOutlined />}
                  label={item.name}
                  onClick={() => go(item.prefix)}
                />
              ))}
            </FinderSidebarSection>
          )}
        </>
      }
      status={t("已选 {0} 首，可跨页继续勾选", selected.size)}
      statusAside={
        <StandardTablePagination
          size="small"
          current={page}
          pageSize={materials.data?.page_size ?? 24}
          total={materials.data?.total}
          onChange={setPage}
          hideOnSinglePage
          showSizeChanger={false}
        />
      }
    >
      <div className="finder-items music-material-browser">
        {error && <Alert type="error" showIcon message={error.message} />}
        <Spin spinning={loading}>
          {!loading && !folders.length && !items.length && (
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description={t("没有匹配的素材")}
            />
          )}
          <ul className={`music-material-entries is-${view}`}>
            {folders.map((item) => (
              <li key={`folder:${item.prefix}`}>
                <button
                  type="button"
                  className="music-material-entry"
                  onClick={() => go(item.prefix)}
                >
                  <FinderKindIcon kind="folder" />
                  <span className="music-material-label">{item.name}</span>
                </button>
              </li>
            ))}
            {items.map((item) => {
              const added = tracks.some((track) => track.id === item.id);
              const checked = selected.has(item.id);
              return (
                <li key={item.id}>
                  <Checkbox
                    className="music-material-entry"
                    checked={added || checked}
                    disabled={
                      busy ||
                      added ||
                      (!checked && selected.size + tracks.length >= 100)
                    }
                    onChange={({ target }) =>
                      onToggle({ id: item.id, name: item.name }, target.checked)
                    }
                  >
                    <FinderKindIcon kind="audio" />
                    <span className="music-material-label">
                      <strong title={item.name}>{item.name}</strong>
                      <small>
                        {formatBytes(item.size_bytes)} ·{" "}
                        {formatModified(item.updated_at)}
                      </small>
                    </span>
                    {added && <Tag>{t("已在播放列表中")}</Tag>}
                  </Checkbox>
                </li>
              );
            })}
          </ul>
        </Spin>
      </div>
    </FinderShell>
  );
}

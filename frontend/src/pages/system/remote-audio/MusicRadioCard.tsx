import {
  ArrowDownOutlined,
  ArrowUpOutlined,
  DeleteOutlined,
  ExportOutlined,
  PlusOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Card,
  Empty,
  Input,
  Modal,
  Popconfirm,
  Space,
  Switch,
  Tag,
  Typography,
  message,
} from "antd";
import { useState } from "react";
import {
  type MusicStation,
  type MusicStationDraft,
  type MusicTrack,
  type RadioMaterial,
  deleteMusicStation,
  fetchMusicStations,
  saveMusicStation,
} from "../../../api/admin/musicRadio";
import { Form } from "../../../components/Form";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { reportError } from "../../../utils/diagnostics";

import { MusicMaterialBrowser } from "./MusicMaterialBrowser";

const stationsKey = ["admin-music-radio"];

function readDuration(id: number) {
  return new Promise<number>((resolve, reject) => {
    const audio = new Audio();
    audio.preload = "metadata";
    const finish = (duration?: number) => {
      window.clearTimeout(timer);
      audio.onloadedmetadata = null;
      audio.onerror = null;
      audio.removeAttribute("src");
      audio.load();
      if (duration && Number.isFinite(duration) && duration >= 1)
        resolve(Math.round(duration * 1000));
      else reject(new Error(t("无法读取素材时长，请换用可播放的音频文件")));
    };
    const timer = window.setTimeout(() => finish(), 12_000);
    audio.onloadedmetadata = () => finish(audio.duration);
    audio.onerror = () => finish();
    audio.src = `/api/uploads/${id}`;
  });
}

function duration(ms: number) {
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

type StationFields = Omit<MusicStationDraft, "tracks">;

function StationEditor({
  station,
  onClose,
}: { station?: MusicStation; onClose: () => void }) {
  const [tracks, setTracks] = useState(station?.tracks ?? []);
  const [browse, setBrowse] = useState(false);
  const [selected, setSelected] = useState<Map<number, RadioMaterial>>(
    () => new Map(),
  );
  const [reading, setReading] = useState(false);
  const [failed, setFailed] = useState<string[]>([]);
  const canAdd = useAuthStore(
    (state) =>
      state.hasPermission("system:upload:list") &&
      state.hasPermission("system:upload:download"),
  );
  const client = useQueryClient();
  const save = useMutation({
    mutationFn: (values: StationFields) =>
      saveMusicStation({ ...values, tracks }, station?.slug),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: stationsKey });
      message.success(t("保存成功"));
      onClose();
    },
    onError: (error) => reportError(error.message, error),
  });

  const add = async () => {
    if (reading || selected.size === 0) return;
    setReading(true);
    setFailed([]);
    try {
      const batch = [...selected.values()];
      const additions: MusicTrack[] = [];
      const failures: RadioMaterial[] = [];
      // Limit concurrent metadata requests and keep the order tracks were checked.
      for (let index = 0; index < batch.length; index += 6) {
        const results = await Promise.all(
          batch.slice(index, index + 6).map(async (item) => {
            const duration_ms = await readDuration(item.id).catch(
              () => undefined,
            );
            return { item, duration_ms };
          }),
        );
        for (const { item, duration_ms } of results) {
          if (duration_ms && duration_ms <= 43_200_000)
            additions.push({ ...item, duration_ms });
          else failures.push(item);
        }
      }
      setTracks((items) =>
        [
          ...items,
          ...additions.filter(
            (track) => !items.some((item) => item.id === track.id),
          ),
        ].slice(0, 100),
      );
      setSelected(new Map(failures.map((item) => [item.id, item])));
      setFailed(failures.map((item) => item.name));
      if (failures.length === 0) setBrowse(false);
    } finally {
      setReading(false);
    }
  };

  const move = (index: number, direction: number) => {
    setTracks((previous) => {
      const items = previous.slice();
      const target = index + direction;
      if (target >= 0 && target < items.length)
        [items[index], items[target]] = [items[target], items[index]];
      return items;
    });
  };

  return (
    <Card
      className="remote-audio-card"
      title={station ? t("编辑音乐电台") : t("新建音乐电台")}
    >
      <Form<StationFields>
        layout="vertical"
        requiredMark={false}
        initialValues={{
          slug: station?.slug,
          title: station?.title,
          enabled: station?.enabled ?? false,
        }}
        onFinish={(values) => save.mutate(values)}
      >
        <div className="remote-audio-public-grid">
          <Form.Item
            name="title"
            label={t("电台名称")}
            rules={[{ required: true, whitespace: true }]}
          >
            <Input maxLength={80} />
          </Form.Item>
          <Form.Item
            name="slug"
            label={t("自定义 URL")}
            rules={[
              {
                required: true,
                pattern: /^[a-z0-9][a-z0-9_-]{1,63}$/i,
                message: t("支持字母、数字、短横线和下划线"),
              },
            ]}
          >
            <Input
              disabled={Boolean(station)}
              addonBefore="/radio/music/"
              maxLength={64}
            />
          </Form.Item>
          <Form.Item
            name="password"
            label={t("访问密码（可选）")}
            extra={
              station?.has_password ? t("留空表示保持当前密码") : undefined
            }
          >
            <Input.Password maxLength={128} autoComplete="new-password" />
          </Form.Item>
          {station?.has_password && (
            <Form.Item
              name="clear_password"
              label={t("移除访问密码")}
              valuePropName="checked"
            >
              <Switch />
            </Form.Item>
          )}
          <Form.Item name="enabled" label={t("开播")} valuePropName="checked">
            <Switch />
          </Form.Item>
        </div>
        <div className="music-radio-list-title">
          <Typography.Title level={5}>{t("循环播放列表")}</Typography.Title>
          {canAdd && (
            <Button
              icon={<PlusOutlined />}
              onClick={() => {
                setSelected(new Map());
                setFailed([]);
                setBrowse(true);
              }}
              disabled={tracks.length >= 100}
            >
              {t("添加素材")}
            </Button>
          )}
        </div>
        {tracks.length === 0 ? (
          <Typography.Paragraph type="secondary">
            {t("请先添加至少一首音乐")}
          </Typography.Paragraph>
        ) : (
          <ol className="music-radio-items">
            {tracks.map((track: MusicTrack, index) => (
              <li key={track.id}>
                <div className="music-radio-item-name">
                  <span>{track.name}</span>
                  <Typography.Text type="secondary">
                    {duration(track.duration_ms)}
                  </Typography.Text>
                </div>
                {canAdd && (
                  <div className="music-radio-actions">
                    <Button
                      type="text"
                      aria-label={t("上移")}
                      icon={<ArrowUpOutlined />}
                      disabled={index === 0}
                      onClick={() => move(index, -1)}
                    />
                    <Button
                      type="text"
                      aria-label={t("下移")}
                      icon={<ArrowDownOutlined />}
                      disabled={index === tracks.length - 1}
                      onClick={() => move(index, 1)}
                    />
                    <Button
                      type="text"
                      danger
                      aria-label={t("移除曲目")}
                      icon={<DeleteOutlined />}
                      onClick={() =>
                        setTracks((items) =>
                          items.filter((item) => item.id !== track.id),
                        )
                      }
                    />
                  </div>
                )}
              </li>
            ))}
          </ol>
        )}
        <Modal
          open={browse && canAdd}
          title={t("从素材库选择音乐")}
          width={1040}
          rootClassName="music-radio-library-modal"
          destroyOnHidden
          onCancel={() => setBrowse(false)}
          onOk={() => void add()}
          cancelText={t("取消")}
          okText={t("添加所选音乐（{0}）", selected.size)}
          confirmLoading={reading}
          closable={!reading}
          keyboard={!reading}
          maskClosable={!reading}
          cancelButtonProps={{ disabled: reading }}
          okButtonProps={{ disabled: selected.size === 0 }}
        >
          <p className="music-radio-library-hint">
            {t(
              "仅列出素材库中已公开的音频。建议上传 MP3 或 M4A，以兼容更多手机浏览器。",
            )}
          </p>
          {failed.length > 0 && (
            <Alert
              type="warning"
              showIcon
              message={t("以下曲目无法读取时长，未加入列表")}
              description={
                <span className="music-radio-failure-list">
                  {failed.join("、")}
                </span>
              }
            />
          )}
          {browse && (
            <MusicMaterialBrowser
              tracks={tracks}
              selected={selected}
              busy={reading}
              onToggle={(item, checked) =>
                setSelected((previous) => {
                  const next = new Map(previous);
                  if (checked) next.set(item.id, item);
                  else next.delete(item.id);
                  return next;
                })
              }
            />
          )}
        </Modal>
        <Space wrap className="music-radio-footer">
          <Button
            type="primary"
            htmlType="submit"
            loading={save.isPending}
            disabled={Boolean(reading)}
          >
            {t("保存设置")}
          </Button>
          <Button onClick={onClose}>{t("取消")}</Button>
        </Space>
      </Form>
    </Card>
  );
}

export function MusicRadioCard() {
  const canEdit = useAuthStore((state) =>
    state.hasPermission("system:remote_audio:listen"),
  );
  const [editing, setEditing] = useState<MusicStation | "new">();
  const stations = useQuery({
    queryKey: stationsKey,
    queryFn: fetchMusicStations,
  });
  const client = useQueryClient();
  const remove = useMutation({
    mutationFn: deleteMusicStation,
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: stationsKey });
    },
    onError: (error) => reportError(error.message, error),
  });
  if (editing && canEdit)
    return (
      <StationEditor
        station={editing === "new" ? undefined : editing}
        onClose={() => setEditing(undefined)}
      />
    );
  return (
    <Card
      className="remote-audio-card"
      title={t("音乐电台")}
      loading={stations.isPending}
      extra={
        canEdit && (
          <Button
            type="primary"
            icon={<PlusOutlined />}
            onClick={() => setEditing("new")}
          >
            {t("新建音乐电台")}
          </Button>
        )
      }
    >
      <Typography.Paragraph type="secondary">
        {t(
          "按播放列表持续排播，不使用服务器扬声器。听众打开链接后从当前曲目加入。",
        )}
      </Typography.Paragraph>
      {stations.isError ? (
        <Alert type="error" message={stations.error.message} />
      ) : stations.data?.length === 0 ? (
        <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} />
      ) : (
        <ul className="music-radio-items music-radio-stations">
          {stations.data?.map((station) => {
            const url = `${window.location.origin}/radio/music/${encodeURIComponent(station.slug)}`;
            return (
              <li key={station.slug}>
                <div className="music-radio-item-name">
                  <strong>{station.title}</strong>
                  <span>
                    <Tag color={station.enabled ? "green" : undefined}>
                      {station.enabled ? t("直播中") : t("未开放")}
                    </Tag>
                    {t("{0} 首音乐", station.tracks.length)}
                  </span>
                  <Typography.Text
                    copyable={{ text: url }}
                  >{`/radio/music/${station.slug}`}</Typography.Text>
                </div>
                <Space wrap className="music-radio-actions">
                  {station.enabled && (
                    <Button
                      icon={<ExportOutlined />}
                      href={url}
                      target="_blank"
                      rel="noopener noreferrer"
                    >
                      {t("打开页面")}
                    </Button>
                  )}
                  {canEdit && (
                    <>
                      <Button onClick={() => setEditing(station)}>
                        {t("编辑")}
                      </Button>
                      <Popconfirm
                        title={t("删除音乐电台？")}
                        onConfirm={() => remove.mutate(station.slug)}
                      >
                        <Button
                          danger
                          loading={
                            remove.isPending &&
                            remove.variables === station.slug
                          }
                        >
                          {t("删除")}
                        </Button>
                      </Popconfirm>
                    </>
                  )}
                </Space>
              </li>
            );
          })}
        </ul>
      )}
    </Card>
  );
}

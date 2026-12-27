import {
  DeleteOutlined,
  DownloadOutlined,
  EditOutlined,
  FileAddOutlined,
  FolderAddOutlined,
  FolderOpenOutlined,
  LinkOutlined,
  PictureOutlined,
  PlusOutlined,
  ReloadOutlined,
  UploadOutlined,
} from "@ant-design/icons";
import {
  Button,
  Dropdown,
  Image,
  Input,
  type MenuProps,
  Modal,
  Space,
  Switch,
  Tooltip,
  message,
} from "antd";
import { useEffect, useRef, useState } from "react";
import { FinderItems } from "../../components/admin/finder/FinderItems";
import {
  FinderProgress,
  FinderShell,
  FinderSidebarItem,
  FinderSidebarSection,
} from "../../components/admin/finder/FinderShell";
import { FinderUploadArea } from "../../components/admin/finder/FinderUploadArea";
import { finderKindOf } from "../../components/admin/finder/finderModel";
import {
  useFinderHistory,
  useFinderView,
} from "../../components/admin/finder/useFinderHistory";
import { t } from "../../i18n";
import { copyText } from "../../utils/copyText";
import { type GuestActions, guestRequest, guestUpload } from "./guest";

type Dialog = {
  action: "create" | "folder" | "rename" | "delete" | "edit" | "preview";
  title: string;
  item?: FileItem;
  value: string;
};
type FileItem = {
  public_url?: string | null;
  name: string;
  dir: boolean;
  size: number;
  path: string;
  modified: string | null;
};
type Result = { items: FileItem[]; more: boolean };

export function SharedFiles({ space, url, onError }: GuestActions) {
  const [path, setPath] = useState("");
  const [keyword, setKeyword] = useState("");
  const [offset, setOffset] = useState(0);
  const [refresh, setRefresh] = useState(0);
  const [result, setResult] = useState<Result>();
  const [loading, setLoading] = useState(true);
  // biome-ignore lint/correctness/useExhaustiveDependencies: Refresh reloads the current folder even when filters did not change.
  useEffect(() => {
    const controller = new AbortController();
    const query = new URLSearchParams({
      path,
      keyword,
      offset: String(offset),
    });
    setLoading(true);
    setSelected(null);
    setResult(undefined);
    guestRequest<Result>(`${url}/files?${query}`, undefined, controller.signal)
      .then((list) => {
        if (!controller.signal.aborted) setResult(list);
      })
      .catch((err) => {
        if (!controller.signal.aborted) onError(err);
      })
      .finally(() => {
        if (!controller.signal.aborted) setLoading(false);
      });
    return () => controller.abort();
  }, [url, path, keyword, offset, refresh, onError]);
  function open(dir: string) {
    setOffset(0);
    setPath(dir);
    setKeyword("");
  }

  const p = space.permissions ?? {};
  const [publish, setPublish] = useState(true);
  const library = space.kind === "library";
  const title = library ? t("素材库") : t("文件管理");
  const [selected, setSelected] = useState<string | null>(null);
  const [view, setView] = useFinderView(`public-${space.kind}`);
  const history = useFinderHistory(path, open);
  const [dialog, setDialog] = useState<Dialog>();
  const [saving, setSaving] = useState(false);
  const [batch, setBatch] = useState<{
    name: string;
    index: number;
    total: number;
  }>();
  const uploadInput = useRef<HTMLInputElement>(null);
  const crumbs = path
    ? path
        .split("/")
        .map((label, i, a) => ({ key: a.slice(0, i + 1).join("/"), label }))
    : [];
  const items = result?.items ?? [];
  const kind = (file: FileItem) =>
    finderKindOf({ name: file.name, isFolder: file.dir });
  const refreshList = () => setRefresh((x) => x + 1);
  const download = (file: FileItem) =>
    `${url}/download?path=${encodeURIComponent(file.path)}`;
  async function upload(files: File[]) {
    if (batch || !p.upload) return;
    const links: string[] = [];
    try {
      for (const [index, file] of files.entries()) {
        setBatch({ name: file.name, index: index + 1, total: files.length });
        try {
          const result = await guestUpload<{ public_url?: string }>(
            `${url}/upload?path=${encodeURIComponent(path)}&publish=${!!p.auto_publish && publish}`,
            file,
          );
          if (result.public_url)
            links.push(new URL(result.public_url, window.location.origin).href);
        } catch (err) {
          onError(err);
        }
      }
    } finally {
      setBatch(undefined);
      if (links.length)
        message.success({
          duration: 8,
          content: (
            <>
              {t("已生成 {0} 个公开链接", links.length)}
              <Button
                size="small"
                type="link"
                onClick={() => void copyText(links.join("\n"))}
              >
                {t("复制链接")}
              </Button>
            </>
          ),
        });
      refreshList();
    }
  }
  function prompt(action: Dialog["action"], title: string, item?: FileItem) {
    setDialog({
      action,
      title,
      item,
      value: action === "rename" ? (item?.name ?? "") : "",
    });
  }
  async function edit(item: FileItem) {
    setSaving(true);
    try {
      const data = await guestRequest<{ content: string }>(`${url}/change`, {
        path: item.path,
        action: "read",
      });
      setDialog({
        action: p.edit ? "edit" : "preview",
        title: item.name,
        item,
        value: data.content,
      });
    } catch (err) {
      onError(err);
    } finally {
      setSaving(false);
    }
  }
  async function save() {
    if (!dialog || saving) return;
    const { action, value, item } = dialog;
    if (action === "preview") return setDialog(undefined);
    setSaving(true);
    try {
      await guestRequest(`${url}/change`, {
        action,
        path: item?.path ?? path,
        ...(action === "edit" ? { content: value } : { name: value }),
      });
      setDialog(undefined);
      if (action === "delete" && items.length === 1 && offset)
        setOffset(offset - 100);
      else refreshList();
    } catch (err) {
      onError(err);
    } finally {
      setSaving(false);
    }
  }
  function activate(key: string) {
    const file = items.find((item) => item.path === key);
    if (!file) return;
    if (file.dir) return open(key);
    if (["image", "video", "audio"].includes(kind(file)))
      return prompt("preview", file.name, file);
    if (["text", "code"].includes(kind(file)) && file.size <= 1024 * 1024)
      return void edit(file);
    const link = document.createElement("a");
    link.href = download(file);
    link.download = file.name;
    link.click();
  }
  const create: NonNullable<MenuProps["items"]> = [];
  if (p.upload)
    create.push({
      key: "upload",
      label: t("上传文件"),
      icon: <UploadOutlined />,
      disabled: !!batch,
      onClick: () => uploadInput.current?.click(),
    });
  if (p.create) {
    create.push({
      key: "create",
      icon: <FileAddOutlined />,
      label: t("新建文件"),
      onClick: () => prompt("create", t("新建文件")),
    });
    if (!library)
      create.push({
        key: "folder",
        icon: <FolderAddOutlined />,
        label: t("新建文件夹"),
        onClick: () => prompt("folder", t("新建文件夹")),
      });
  }
  function menu(key: string) {
    const file = items.find((x) => x.path === key);
    if (!file) return [];
    const actions: NonNullable<MenuProps["items"]> = [];
    if (file.dir)
      actions.push({
        key: "open",
        label: t("打开"),
        icon: <FolderOpenOutlined />,
        onClick: () => open(key),
      });
    else {
      actions.push({
        key: "download",
        icon: <DownloadOutlined />,
        label: (
          <a href={download(file)} download={file.name}>
            {t("下载")}
          </a>
        ),
      });
      if (file.public_url) {
        const href = new URL(file.public_url, window.location.origin).href;
        actions.push({
          key: "copy-link",
          icon: <LinkOutlined />,
          label: t("复制公开链接"),
          onClick: () => void copyText(href),
        });
      }
      if (p.edit && ["text", "code", "sheet", "file"].includes(kind(file)))
        actions.push({
          key: "edit",
          icon: <EditOutlined />,
          label: t("编辑文本"),
          onClick: () => void edit(file),
        });
    }
    if (p.rename)
      actions.push({
        key: "rename",
        label: t("重命名"),
        onClick: () => prompt("rename", t("重命名"), file),
      });
    if (p.delete)
      actions.push({
        key: "delete",
        danger: true,
        icon: <DeleteOutlined />,
        label: t("删除"),
        onClick: () => prompt("delete", t("删除"), file),
      });
    return actions;
  }
  const preview = dialog?.action === "preview" ? dialog.item : undefined;
  return (
    <>
      <FinderShell
        label={title}
        rootLabel={space.name}
        crumbs={crumbs}
        onCrumbClick={(key) => open(key ?? "")}
        nav={{
          canBack: history.canBack,
          canForward: history.canForward,
          canUp: !!path,
          onUp: () => open(crumbs.at(-2)?.key ?? ""),
          onBack: history.back,
          onForward: history.forward,
        }}
        search={{
          value: keyword,
          placeholder: t("搜索文件"),
          onChange: (value) => {
            setKeyword(value);
            setOffset(0);
          },
        }}
        view={view}
        onViewChange={setView}
        actions={
          <>
            {p.upload && p.auto_publish && (
              <Tooltip title={t("公开链接无需入口密码即可访问")}>
                <Switch
                  checked={publish}
                  onChange={setPublish}
                  disabled={!!batch}
                  aria-label={t("上传后默认公开链接")}
                  checkedChildren={t("公开链接")}
                  unCheckedChildren={t("仅入口内")}
                />
              </Tooltip>
            )}
            {create.length > 0 && (
              <Dropdown
                menu={{ items: create }}
                trigger={["click"]}
                placement="bottomRight"
              >
                <Button
                  type="primary"
                  size="small"
                  icon={p.create ? <PlusOutlined /> : <UploadOutlined />}
                  aria-label={p.create ? t("新建") : t("上传")}
                >
                  <span className="finder-action-label">
                    {p.create ? t("新建") : t("上传")}
                  </span>
                </Button>
              </Dropdown>
            )}
            <Tooltip title={t("刷新")}>
              <Button
                type="text"
                size="small"
                icon={<ReloadOutlined />}
                aria-label={t("刷新")}
                onClick={refreshList}
              />
            </Tooltip>
          </>
        }
        sidebar={
          <FinderSidebarSection title={title}>
            <FinderSidebarItem
              active={!path}
              label={space.name}
              icon={library ? <PictureOutlined /> : <FolderOpenOutlined />}
              onClick={() => open("")}
            />
            {crumbs.map((c) => (
              <FinderSidebarItem
                key={c.key}
                active={path === c.key}
                label={c.label}
                icon={<FolderOpenOutlined />}
                onClick={() => open(c.key)}
              />
            ))}
            {items
              .filter((item) => item.dir)
              .map((item) => (
                <FinderSidebarItem
                  key={item.path}
                  label={item.name}
                  icon={<FolderOpenOutlined />}
                  onClick={() => open(item.path)}
                />
              ))}
          </FinderSidebarSection>
        }
        status={t("{0} 个项目", items.length)}
        statusAside={
          (offset > 0 || result?.more) && (
            <Space>
              <Button
                size="small"
                disabled={!offset || loading}
                onClick={() => setOffset(offset - 100)}
              >
                {t("上一页")}
              </Button>
              <Button
                size="small"
                disabled={!result?.more || loading}
                onClick={() => setOffset(offset + 100)}
              >
                {t("下一页")}
              </Button>
            </Space>
          )
        }
        overlay={
          batch && (
            <FinderProgress
              name={batch.name}
              batch={batch}
              percent={Math.floor((100 * (batch.index - 1)) / batch.total)}
            />
          )
        }
      >
        <FinderUploadArea
          inputRef={uploadInput}
          enabled={!!p.upload && !batch}
          onFiles={upload}
        >
          <FinderItems
            view={view}
            items={items.map((file) => ({
              key: file.path,
              kind: kind(file),
              name: file.name,
              sizeBytes: file.dir ? null : file.size,
              modifiedAt: file.modified,
              badge: file.public_url
                ? { label: t("公开"), tone: "green" }
                : undefined,
            }))}
            loading={loading || saving}
            selectedKey={selected}
            onSelect={setSelected}
            onOpen={activate}
            menuItems={menu}
            backgroundMenu={create}
          />
        </FinderUploadArea>
      </FinderShell>
      {dialog && (
        <Modal
          open
          title={dialog.title}
          width={dialog.action === "edit" || preview ? 800 : 440}
          confirmLoading={saving}
          onCancel={() => setDialog(undefined)}
          onOk={save}
          okButtonProps={{ danger: dialog.action === "delete" }}
          okText={dialog.action === "delete" ? t("删除") : t("保存")}
          footer={
            preview ? (
              <Button
                href={download(preview)}
                download={preview.name}
                icon={<DownloadOutlined />}
              >
                {t("下载")}
              </Button>
            ) : undefined
          }
        >
          {preview ? (
            kind(preview) === "image" ? (
              <Image src={download(preview)} alt={preview.name} />
            ) : kind(preview) === "video" ? (
              <video
                controls
                src={download(preview)}
                style={{ maxWidth: "100%" }}
              >
                <track kind="captions" />
              </video>
            ) : kind(preview) === "audio" ? (
              <audio controls src={download(preview)}>
                <track kind="captions" />
              </audio>
            ) : (
              <Input.TextArea
                rows={16}
                readOnly
                value={dialog.value}
                style={{ fontFamily: "monospace" }}
              />
            )
          ) : dialog.action === "delete" ? (
            <p>
              {t("移至回收站")} · {dialog.item?.name}
            </p>
          ) : dialog.action === "edit" ? (
            <Input.TextArea
              rows={16}
              value={dialog.value}
              style={{ fontFamily: "monospace" }}
              onChange={(e) => setDialog({ ...dialog, value: e.target.value })}
            />
          ) : (
            <Input
              autoFocus
              placeholder={
                dialog.action === "folder" ? t("文件夹名称") : t("文件名")
              }
              value={dialog.value}
              onChange={(e) => setDialog({ ...dialog, value: e.target.value })}
              onPressEnter={save}
            />
          )}
        </Modal>
      )}
    </>
  );
}

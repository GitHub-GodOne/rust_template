import {
  CloseOutlined,
  FileOutlined,
  PictureOutlined,
} from "@ant-design/icons";
import { useEffect, useState } from "react";
import { uploadManagedFile } from "../../../api/admin/files";
import { t } from "../../../i18n";

const vision = /^image\/(png|jpeg|webp|gif)$/i;
export function canAttach(files: File[]) {
  if (files.length > 12) throw new Error(t("每次最多添加 12 个附件"));
  const total = files
    .filter((f) => vision.test(f.type))
    .reduce((n, f) => n + f.size, 0);
  if (total > 4 * 1024 * 1024)
    throw new Error(t("每条消息中的图片总大小不能超过 4 MiB"));
}
function dataURL(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}
// Cache successful uploads across retries of a partially failed batch.
const uploaded = new WeakMap<File, { key: string; path: string }>();
export async function prepareAttachments(files: File[], key: string) {
  const images: string[] = [];
  const paths: string[] = [];
  for (const file of files) {
    if (vision.test(file.type)) images.push(await dataURL(file));
    else {
      const cached = uploaded.get(file);
      const path =
        cached?.key === key
          ? cached.path
          : (await uploadManagedFile(file, { root_key: key, attachment: true }))
              .path;
      uploaded.set(file, { key, path });
      paths.push(path);
    }
  }
  return { images, paths };
}
function FileBadge({
  file,
  remove,
  disabled,
}: { file: File; remove: () => void; disabled: boolean }) {
  const [src, preview] = useState("");
  useEffect(() => {
    if (!vision.test(file.type)) return;
    const url = URL.createObjectURL(file);
    preview(url);
    return () => URL.revokeObjectURL(url);
  }, [file]);
  return (
    <button
      type="button"
      className="cl-attachment"
      disabled={disabled}
      onClick={remove}
      title={file.name}
      aria-label={t("移除附件 {0}", file.name)}
    >
      {src ? (
        <img src={src} alt="" />
      ) : vision.test(file.type) ? (
        <PictureOutlined />
      ) : (
        <FileOutlined />
      )}
      <span>{file.name}</span>
      <CloseOutlined />
    </button>
  );
}
export function ChatAttachments({
  files,
  disabled,
  onChange,
}: { files: File[]; disabled: boolean; onChange: (files: File[]) => void }) {
  return (
    <div className="cl-attachments">
      {files.map((file, i) => (
        <FileBadge
          key={`${i}-${file.name}-${file.lastModified}`}
          file={file}
          disabled={disabled}
          remove={() => onChange(files.filter((_, at) => i !== at))}
        />
      ))}
    </div>
  );
}

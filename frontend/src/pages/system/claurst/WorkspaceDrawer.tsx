import { Drawer, Modal, Spin } from "antd";
import { Suspense, lazy, useState } from "react";
import type { Directory } from "../../../api/admin/claurst";
import { t } from "../../../i18n";
const Files = lazy(() =>
  import("../files/FilesPage").then((m) => ({ default: m.FilesPage })),
);

export function WorkspaceDrawer({
  folder,
  file,
  close,
}: { folder: Directory; file: string; close: () => void }) {
  const [dirty, setDirty] = useState(false);
  return (
    <Drawer
      open
      width="min(1140px,100vw)"
      title={folder.name}
      rootClassName="cl-workspace-files"
      onClose={() => {
        if (!dirty) close();
        else
          Modal.confirm({
            title: t("放弃未保存的修改？"),
            okText: t("关闭"),
            cancelText: t("继续编辑"),
            onOk: close,
          });
      }}
    >
      <Suspense fallback={<Spin />}>
        <Files
          key={folder.root_key}
          initialFile={file}
          workspaceRoot={{
            key: folder.root_key,
            name: folder.name,
            local_root: folder.path,
            url_path: "",
            enabled: true,
          }}
          onDirtyChange={setDirty}
        />
      </Suspense>
    </Drawer>
  );
}

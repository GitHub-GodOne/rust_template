import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Descriptions,
  Input,
  Modal,
  Radio,
  Select,
  Space,
  Spin,
  message,
} from "antd";
import { useState } from "react";
import {
  type BackupRecord,
  fetchBackupArchive,
  restoreBackup,
} from "../../../api/admin/backups";
import { t } from "../../../i18n";

const confirmation = "RESTORE DATABASE";

export function BackupRestoreDialog({
  backup,
  onClose,
}: { backup: BackupRecord; onClose: () => void }) {
  const queryClient = useQueryClient();
  const [mode, setMode] = useState<"selected" | "all">("selected");
  const [ids, setIds] = useState<number[]>([]);
  const [phrase, setPhrase] = useState("");
  const archive = useQuery({
    queryKey: ["backup-archive", backup.id, backup.sha256],
    queryFn: () => fetchBackupArchive(backup.id),
    retry: false,
  });
  const restore = useMutation({
    mutationFn: () =>
      restoreBackup(backup.id, {
        confirm_phrase: phrase,
        ...(mode === "selected" ? { table_ids: ids } : {}),
      }),
    onSuccess: (record) => {
      queryClient.invalidateQueries({ queryKey: ["admin-backups"] });
      queryClient.invalidateQueries({ queryKey: ["admin-backup-restores"] });
      if (record.status === "success") {
        message.success(t("数据库还原已执行"));
        onClose();
      }
    },
  });
  const canRestore =
    archive.isSuccess &&
    phrase.trim() === confirmation &&
    (mode === "all" || ids.length > 0) &&
    !restore.isPending;
  const qualified = (name: string) =>
    /^[a-z_][a-z0-9_]*$/.test(name) ? name : `"${name.replaceAll('"', '""')}"`;

  return (
    <Modal
      open
      title={t("确认还原数据库")}
      okText={t("确认还原")}
      confirmLoading={restore.isPending}
      okButtonProps={{ danger: true, disabled: !canRestore }}
      closable={!restore.isPending}
      maskClosable={false}
      cancelButtonProps={{ disabled: restore.isPending }}
      onCancel={() => {
        if (!restore.isPending) onClose();
      }}
      onOk={() => {
        if (canRestore) restore.mutate();
      }}
    >
      <Space direction="vertical" size="middle" style={{ width: "100%" }}>
        <Descriptions column={1} bordered size="small">
          <Descriptions.Item label={t("备份数据库")}>
            {archive.data?.database ??
              backup.database_label ??
              t("当前项目数据库")}
          </Descriptions.Item>
          {archive.data && (
            <Descriptions.Item label={t("可选表数")}>
              {archive.data.tables.length}
            </Descriptions.Item>
          )}
          <Descriptions.Item label={t("文件名")}>
            {backup.filename}
          </Descriptions.Item>
          <Descriptions.Item label={t("开始时间")}>
            {backup.started_at}
          </Descriptions.Item>
          <Descriptions.Item label="SHA-256">
            <code style={{ overflowWrap: "anywhere" }}>{backup.sha256}</code>
          </Descriptions.Item>
          {archive.data && (
            <Descriptions.Item label="PostgreSQL / pg_dump">
              {archive.data.server_version} / {archive.data.dump_version}
            </Descriptions.Item>
          )}
        </Descriptions>
        {archive.isPending && (
          <Spin size="small" aria-label={t("正在读取备份清单")} />
        )}
        {archive.isError && (
          <Alert showIcon type="error" message={archive.error.message} />
        )}
        {!!archive.data?.full_restore_only && (
          <Alert
            showIcon
            type="info"
            message={t(
              "有 {0} 个表数据条目仅支持整库还原。",
              archive.data.full_restore_only,
            )}
          />
        )}
        <Radio.Group
          value={mode}
          onChange={(e) => setMode(e.target.value)}
          disabled={restore.isPending}
        >
          <Radio.Button value="selected">{t("指定表")}</Radio.Button>
          <Radio.Button value="all">{t("全部表（整库还原）")}</Radio.Button>
        </Radio.Group>
        {archive.data?.tables.length === 0 &&
          !archive.data.full_restore_only && (
            <Alert
              showIcon
              type="info"
              message={t("此归档没有表数据条目。请核对备份数据库后重新备份。")}
            />
          )}
        {mode === "selected" &&
          archive.isSuccess &&
          archive.data.tables.length > 0 && (
            <Select
              mode="multiple"
              allowClear
              showSearch
              optionFilterProp="label"
              disabled={!archive.isSuccess || restore.isPending}
              placeholder={t("搜索并选择要还原的表")}
              style={{ width: "100%" }}
              value={ids}
              onChange={setIds}
              options={archive.data?.tables.map((table) => ({
                value: table.id,
                label: `${qualified(table.schema)}.${qualified(table.name)}`,
              }))}
            />
          )}
        <Alert
          showIcon
          type="warning"
          message={
            mode === "all"
              ? t("先创建安全备份，再按备份重建目标库中的对象和数据。")
              : t(
                  "先创建安全备份，再替换选定表的数据。未选表的外键阻止还原时，整次操作会回滚。",
                )
          }
        />
        <label htmlFor="backup-restore-confirmation">
          {t("输入 {0} 确认还原", confirmation)}
          <Input
            id="backup-restore-confirmation"
            value={phrase}
            disabled={restore.isPending}
            autoComplete="off"
            onChange={(e) => setPhrase(e.target.value)}
          />
        </label>
        {restore.data?.status === "failed" && (
          <Alert
            showIcon
            type="error"
            message={t("还原失败")}
            description={
              <span style={{ whiteSpace: "pre-wrap" }}>
                {restore.data.error_message}
              </span>
            }
          />
        )}
      </Space>
    </Modal>
  );
}

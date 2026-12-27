import { CodeOutlined } from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Tooltip } from "antd";
import { useEffect } from "react";
import { fetchPreference, savePreference } from "../../../api/preferences";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { reportError } from "../../../utils/diagnostics";
import { SshCommandsDrawer } from "../ssh/SshCommandsDrawer";
import {
  type SshQuickCommand,
  normalizeSshCommands,
  sshCommandInput,
  toSshCommandsPreference,
} from "../ssh/sshCommands";

export function CommandsButton({
  onClick,
  compact = false,
}: { onClick: () => void; compact?: boolean }) {
  const button = (
    <Button
      type={compact ? "text" : "default"}
      icon={<CodeOutlined />}
      aria-label={t("快捷命令")}
      onClick={onClick}
    >
      {!compact && t("快捷命令")}
    </Button>
  );
  return compact ? <Tooltip title={t("快捷命令")}>{button}</Tooltip> : button;
}

export function RemoteCommands({
  protocol,
  connected,
  onClose,
  typeText,
}: {
  protocol: "vnc" | "rdp";
  connected: boolean;
  onClose: () => void;
  typeText: (text: string) => boolean;
}) {
  const user = useAuthStore((s) => s.user?.pid);
  const client = useQueryClient();
  const key = `${protocol}_commands`;
  const queryKey = ["user-preference", key, user];
  const list = useQuery({
    queryKey,
    enabled: !!user,
    queryFn: async () =>
      normalizeSshCommands((await fetchPreference<unknown>(key)).value),
  });
  useEffect(() => {
    if (list.error) reportError(t("加载快捷命令失败"), list.error);
  }, [list.error]);
  const save = useMutation({
    mutationFn: (commands: SshQuickCommand[]) =>
      savePreference(key, toSshCommandsPreference(commands)),
  });
  return (
    <SshCommandsDrawer
      open
      remoteDesktop
      commands={list.data ?? []}
      loading={list.isFetching}
      saving={save.isPending || !list.isSuccess}
      canRun={connected}
      onClose={onClose}
      onSave={async (commands) => {
        if (!list.isSuccess) return false;
        try {
          const updated = await save.mutateAsync(commands);
          client.setQueryData(queryKey, normalizeSshCommands(updated.value));
          return true;
        } catch (error) {
          reportError(t("保存失败"), error);
          return false;
        }
      }}
      onRun={(item) => {
        if (connected && typeText(sshCommandInput(item))) onClose();
      }}
    />
  );
}

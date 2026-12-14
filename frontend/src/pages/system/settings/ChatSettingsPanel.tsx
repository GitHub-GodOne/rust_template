import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Card, InputNumber, Space, message } from "antd";
import { useState } from "react";
import {
  createSetting,
  fetchSettings,
  updateSetting,
} from "../../../api/admin/settings";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { t } from "../../../i18n";

export function ChatSettingsPanel() {
  const [draft, setDraft] = useState<number | null>();
  const client = useQueryClient();
  const query = useQuery({
    queryKey: ["im-settings"],
    queryFn: () => fetchSettings({ keyword: "im.max_message_chars" }),
  });
  const setting = query.data?.items.find(
    (item) => item.key === "im.max_message_chars",
  );
  const value =
    draft === undefined ? (setting ? Number(setting.value) : 5000) : draft;
  const save = useMutation({
    mutationFn: async () => {
      if (value == null) return;
      if (setting) {
        await updateSetting(setting.id, { ...setting, value: String(value) });
      } else {
        await createSetting({
          key: "im.max_message_chars",
          name: t("单条消息字数上限"),
          group_key: "im",
          value: String(value),
          value_type: "number",
          default_value: "5000",
          is_builtin: true,
        });
      }
    },
    onSuccess: async () => {
      await Promise.all(
        ["im-settings", "admin-settings", "im-conversation"].map((key) =>
          client.invalidateQueries({ queryKey: [key] }),
        ),
      );
      setDraft(undefined);
      message.success(t("配置已保存"));
    },
  });
  return (
    <Card
      className="admin-card"
      title={t("在线聊天")}
      loading={query.isLoading}
    >
      <Space direction="vertical" size="middle">
        <label htmlFor="im-message-limit">{t("单条消息字数上限")}</label>
        <InputNumber
          id="im-message-limit"
          min={1}
          max={100000}
          precision={0}
          value={value}
          onChange={setDraft}
          disabled={!query.isSuccess}
        />
        <PermissionButton
          type="primary"
          permission={
            setting ? "system:setting:update" : "system:setting:create"
          }
          loading={save.isPending}
          disabled={
            !query.isSuccess ||
            !Number.isInteger(value) ||
            value == null ||
            value < 1 ||
            value > 100000 ||
            String(value) === setting?.value
          }
          onClick={() => save.mutate()}
        >
          {t("保存")}
        </PermissionButton>
      </Space>
    </Card>
  );
}

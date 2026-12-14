import { SaveOutlined } from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Alert, Button, Skeleton, Tag, message } from "antd";
import { useState } from "react";
import { contentApi } from "../../../api/admin/content";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { t, tData } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import "./blog-appearance.css";

export function BlogAppearanceTab({ siteId }: { siteId: number }) {
  const { fetchBlogAppearance, saveBlogAppearance } = contentApi(siteId);
  const appearanceKey = ["admin-blog-appearance", siteId];
  const cache = useQueryClient();
  const canSave = useAuthStore((state) =>
    state.hasPermission("system:content_article:update"),
  );
  const [draft, setDraft] = useState<string>();
  const appearance = useQuery({
    queryKey: appearanceKey,
    queryFn: fetchBlogAppearance,
  });
  const save = useMutation({
    mutationFn: saveBlogAppearance,
    onSuccess: (data) => {
      cache.setQueryData(appearanceKey, data);
      cache.invalidateQueries({ queryKey: ["admin-blog-sites"] });
      setDraft(undefined);
      message.success(t("博客主题已保存"));
    },
  });
  if (appearance.isError) {
    return (
      <Alert
        type="error"
        showIcon
        message={t("无法加载博客外观")}
        action={
          <Button onClick={() => appearance.refetch()}>{t("重试")}</Button>
        }
      />
    );
  }
  if (!appearance.data) return <Skeleton active />;
  const current = appearance.data.theme;
  const selected = draft ?? current;
  return (
    <div className="blog-appearance">
      <fieldset className="blog-themes" disabled={!canSave || save.isPending}>
        <legend className="visually-hidden">{t("选择博客主题")}</legend>
        {appearance.data.themes.map((theme) => (
          <label
            key={theme.id}
            className="blog-theme"
            data-selected={selected === theme.id}
          >
            <span className="blog-theme-preview" aria-hidden="true">
              <img
                alt=""
                src={`/blog-themes/${encodeURIComponent(theme.id)}.webp`}
                onError={(event) => {
                  event.currentTarget.hidden = true;
                }}
              />
            </span>
            <span className="blog-theme-name">
              <input
                type="radio"
                name="blog-theme"
                checked={selected === theme.id}
                onChange={() => setDraft(theme.id)}
              />
              <strong>{tData(theme.name)}</strong>
              {current === theme.id && <Tag color="green">{t("当前主题")}</Tag>}
            </span>
            <span className="blog-theme-description">
              {tData(theme.description)}
            </span>
          </label>
        ))}
      </fieldset>
      <PermissionButton
        type="primary"
        icon={<SaveOutlined />}
        permission="system:content_article:update"
        disabled={selected === current}
        loading={save.isPending}
        onClick={() => save.mutate(selected)}
      >
        {t("保存主题")}
      </PermissionButton>
    </div>
  );
}

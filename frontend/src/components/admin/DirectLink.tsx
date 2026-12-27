import { LinkOutlined } from "@ant-design/icons";
import { Button, Tooltip } from "antd";
import { useState } from "react";
import { type ApiResponse, unwrap } from "../../api/auth";
import { apiClient } from "../../api/client";
import { t } from "../../i18n";
import { copyText } from "../../utils/copyText";

type Resource = { spaceId: number } | { root_key: string; path: string };

export async function copyDirectLink(link: string, resource: Resource) {
  const space = "spaceId" in resource;
  const endpoint = space
    ? `/admin/public-spaces/${resource.spaceId}/invitation`
    : "/admin/files/invitation";
  const { access } = unwrap(
    (
      await apiClient.post<ApiResponse<{ access: string }>>(
        endpoint,
        space ? undefined : resource,
      )
    ).data,
  );
  const url = new URL(link, window.location.origin);
  url.hash = `access=${access}`;
  await copyText(url.href);
}
export function DirectLink({
  link,
  resource,
}: { link: string; resource: Resource }) {
  const [copying, setCopying] = useState(false);
  return (
    <Tooltip title={t("持有此链接即可访问，修改访问设置后失效")}>
      <Button
        type="link"
        size="small"
        icon={<LinkOutlined />}
        loading={copying}
        onClick={async () => {
          setCopying(true);
          try {
            await copyDirectLink(link, resource);
          } catch {
            /* API errors are shown by the central interceptor. */
          } finally {
            setCopying(false);
          }
        }}
      >
        {t("复制直达链接")}
      </Button>
    </Tooltip>
  );
}

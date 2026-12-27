import { HomeOutlined } from "@ant-design/icons";
import { Button } from "antd";
import { useNavigate } from "react-router-dom";
import { t } from "../i18n";

export function WorkspaceHome({
  mobileOnly = false,
}: { mobileOnly?: boolean }) {
  const navigate = useNavigate();
  return (
    <Button
      type="text"
      className={mobileOnly ? "workspace-home mobile-only" : "workspace-home"}
      icon={<HomeOutlined />}
      aria-label={t("返回首页")}
      title={t("返回首页")}
      onClick={() => navigate("/admin/dashboard")}
    />
  );
}

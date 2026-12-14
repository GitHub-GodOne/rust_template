import { t } from "../../../i18n";

export function ViewportZoomBadge({
  scale,
  onFit,
}: { scale: number; onFit: () => void }) {
  return (
    <div className="remote-zoom-badge">
      <span>{Math.round(scale * 100)}%</span>
      <button type="button" onClick={onFit}>
        {t("适应窗口")}
      </button>
    </div>
  );
}

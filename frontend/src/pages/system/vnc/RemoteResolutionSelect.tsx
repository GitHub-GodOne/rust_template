import { Select } from "antd";
import { useState } from "react";
import { t } from "../../../i18n";
import { storeValue, storedValue } from "./viewerPrefs";

const presets = [
  "auto", "1280x720", "1366x768", "1600x900", "1920x1080", "2560x1440",
] as const;

export type RemoteResolution = (typeof presets)[number];

export function useResolutionPreference(key: string, fallback: () => RemoteResolution) {
  const [resolution, setResolution] = useState<RemoteResolution>(() => {
    const saved = storedValue(key, fallback);
    return presets.find((preset) => preset === saved) ?? fallback();
  });
  function changeResolution(value: RemoteResolution) {
    storeValue(key, value);
    setResolution(value);
  }
  return [resolution, changeResolution] as const;
}

export function RemoteResolutionSelect({ value, onChange }: {
  value: RemoteResolution;
  onChange: (value: RemoteResolution) => void;
}) {
  return (
    <Select<RemoteResolution>
      className="full-width"
      aria-label={t("远程分辨率")}
      value={value}
      onChange={onChange}
      getPopupContainer={(trigger) => trigger.parentElement ?? document.body}
      options={presets.map((preset) => ({
        value: preset,
        label: preset === "auto" ? t("自动（与当前窗口一样大）") : preset.replace("x", " × "),
      }))}
    />
  );
}

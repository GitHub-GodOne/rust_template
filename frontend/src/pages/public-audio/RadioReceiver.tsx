import type { ReactNode } from "react";
import { t } from "../../i18n";
import "./publicRemoteAudio.css";

export function RadioShell({
  children,
  picker,
}: {
  children: ReactNode;
  picker?: ReactNode;
}) {
  return (
    <main className="public-radio-shell">
      <div className="public-radio-content">
        <div className="public-radio-directory">
          <header className="radio-masthead">
            <span className="radio-wordmark">
              <span aria-hidden="true" className="radio-signal-mark" />
              {t("收听电台")}
            </span>
            {picker}
          </header>
          {children}
        </div>
      </div>
    </main>
  );
}

export function RadioFace({
  title,
  subtitle,
  status,
  playing = false,
}: {
  title: string;
  subtitle?: string;
  status: string;
  playing?: boolean;
}) {
  return (
    <header className="radio-face" data-playing={playing}>
      <div className="radio-face-copy">
        <output className="radio-indicator">
          <span aria-hidden="true" />
          {status}
        </output>
        <h1 id="public-radio-title">{title}</h1>
        {subtitle && <p>{subtitle}</p>}
      </div>
      <div className="radio-speaker" aria-hidden="true" />
      <div className="radio-dial" aria-hidden="true" />
    </header>
  );
}

export function ListenButton({
  stop,
  label,
}: {
  stop: boolean;
  label: string;
}) {
  return (
    <button className="public-radio-play" type="submit">
      <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
        {stop ? (
          <rect x="6" y="6" width="12" height="12" rx="2" />
        ) : (
          <path d="M7 4.8a1 1 0 0 1 1.5-.86l11 7.2a1 1 0 0 1 0 1.72l-11 7.2A1 1 0 0 1 7 19.2Z" />
        )}
      </svg>
      {label}
    </button>
  );
}

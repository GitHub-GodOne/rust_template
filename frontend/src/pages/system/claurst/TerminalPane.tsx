import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import {
  forwardRef,
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
} from "react";
import "@xterm/xterm/css/xterm.css";
import { t } from "../../../i18n";

export type TerminalHandle = {
  write: (bytes: Uint8Array) => void;
  reset: () => void;
  fit: () => void;
  focus: () => void;
  cols: () => number;
  rows: () => number;
  stage: (s: string) => void;
};
type Props = {
  active: boolean;
  send: (text: string) => void;
  control: (value: object) => void;
};
export const TerminalPane = forwardRef<TerminalHandle, Props>(
  function TerminalPane(props, ref) {
    const holder = useRef<HTMLDivElement>(null);
    const api = useRef<Terminal>();
    const addon = useRef<FitAddon>();
    const latest = useRef(props);
    latest.current = props;
    const [buffer, setBuffer] = useState("");
    useImperativeHandle(
      ref,
      () => ({
        write: (bytes) => api.current?.write(bytes),
        fit: () => addon.current?.fit(),
        focus: () => api.current?.focus(),
        reset: () => {
          api.current?.reset();
          setBuffer("");
        },
        rows: () => api.current?.rows ?? 30,
        cols: () => api.current?.cols ?? 100,
        stage: setBuffer,
      }),
      [],
    );
    useEffect(() => {
      const el = holder.current;
      if (!el) return;
      const term = new Terminal({
        fontSize: 14,
        lineHeight: 1.22,
        fontFamily: "Cascadia Mono, Menlo, Consolas, monospace",
        cursorBlink: true,
        scrollback: 15000,
        theme: {
          background: "#1e1e20",
          foreground: "#f4f1eb",
          cursor: "#e6926e",
          selectionBackground: "#54515a",
        },
      });
      const fit = new FitAddon();
      term.loadAddon(fit);
      term.open(el);
      fit.fit();
      api.current = term;
      addon.current = fit;
      term.onData((s) => latest.current.send(s));
      term.onResize(({ rows, cols }) =>
        latest.current.control({ type: "resize", rows, cols }),
      );
      const resize = new ResizeObserver(() => {
        if (el.clientWidth && el.clientHeight) fit.fit();
      });
      resize.observe(el);
      return () => {
        resize.disconnect();
        term.dispose();
        api.current = undefined;
        addon.current = undefined;
      };
    }, []);
    return (
      <div className="cl-terminal">
        <div ref={holder} className="cl-screen" />
        <div className="cl-keys">
          {[
            ["Esc", "\x1b"],
            ["Tab", "\t"],
            ["↑", "\x1b[A"],
            ["↓", "\x1b[B"],
            ["←", "\x1b[D"],
            ["→", "\x1b[C"],
            ["Ctrl+C", "\x03"],
            ["Ctrl+O", "\x0f"],
            ["Ctrl+D", "\x04"],
            ["Enter", "\r"],
          ].map(([key, value]) => (
            <button
              disabled={!props.active}
              type="button"
              key={key}
              onClick={() => props.send(value)}
            >
              {key}
            </button>
          ))}
        </div>
        <form
          className="cl-stdin"
          onSubmit={(e) => {
            e.preventDefault();
            if (!props.active) return;
            props.control({ type: "submit", text: buffer });
            setBuffer("");
            api.current?.focus();
          }}
        >
          <input
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            value={buffer}
            onChange={(e) => setBuffer(e.target.value)}
            placeholder={t("向当前终端输入命令或文字")}
          />
          <button type="submit" disabled={!props.active}>
            {t("发送")}
          </button>
        </form>
      </div>
    );
  },
);

import { storeFlag, storedFlag } from "./viewerPrefs";
import { KEYS, type KeyStroke, letterKey } from "./vncInput";

/** Pressed on the remote computer once its clipboard holds the text. */
const PASTE_KEYS: KeyStroke[] = [KEYS.ctrl, letterKey("v")];
/** Gives the server time to apply the new clipboard before Ctrl+V. */
const PASTE_DELAY_MS = 200;
export type SendClipboard = (
  text: string,
  paste?: boolean,
) => boolean | "typed";

/** Puts `text` on the remote clipboard and presses Ctrl+V there. */
export function pasteIntoRemote(
  text: string,
  onPasteToRemote: SendClipboard,
  onStrokes: (strokes: KeyStroke[]) => void,
) {
  const sent = onPasteToRemote(text, true);
  if (!sent) {
    return false;
  }
  if (sent !== "typed")
    window.setTimeout(() => onStrokes(PASTE_KEYS), PASTE_DELAY_MS);
  return true;
}

const preferenceKey = "remote-desktop.share-text-clipboard";
const preferenceEvent = "remote-clipboard-preference";
let enabled = storedFlag(preferenceKey, () => true);

export const clipboardEnabled = () => enabled;
export function setClipboardEnabled(value: boolean) {
  enabled = value;
  storeFlag(preferenceKey, value);
  window.dispatchEvent(new Event(preferenceEvent));
}

export function subscribeClipboard(listener: () => void) {
  const sync = (event: StorageEvent) => {
    if (event.key === preferenceKey || event.key === null) {
      enabled = storedFlag(preferenceKey, () => true);
      listener();
    }
  };
  window.addEventListener(preferenceEvent, listener);
  window.addEventListener("storage", sync);
  return () => {
    window.removeEventListener(preferenceEvent, listener);
    window.removeEventListener("storage", sync);
  };
}

function focusedSurface() {
  return document.visibilityState === "visible" && document.hasFocus()
    ? document.activeElement?.closest<HTMLElement>("[data-remote-clipboard]")
    : null;
}

export function receiveRemoteText(session: string, text: string) {
  if (enabled && focusedSurface()?.dataset.remoteClipboard === session) {
    // The drawer retains the offer when the browser denies clipboard access.
    void navigator.clipboard?.writeText(text).catch(() => {});
  }
}

export type PasteTarget = {
  session: string | null;
  write: SendClipboard;
  strokes: (keys: KeyStroke[]) => void;
  release: (key: KeyStroke) => void;
};

export function listenForRemotePaste(getTarget: () => PasteTarget) {
  let pending: number | undefined;
  let revision = 0;
  const modifiers = new Map<string, KeyStroke>();
  const modifierKeys: Record<string, KeyStroke> = {
    ControlLeft: KEYS.ctrl,
    ControlRight: { code: "ControlRight", keysym: 0xffe4 },
    MetaLeft: KEYS.meta,
    MetaRight: { code: "MetaRight", keysym: 0xffec },
    ShiftLeft: KEYS.shift,
    ShiftRight: { code: "ShiftRight", keysym: 0xffe2 },
  };
  const surface = () => {
    const element = focusedSurface();
    return enabled && element?.dataset.remoteClipboard === getTarget().session
      ? element
      : null;
  };
  const valid = (original: HTMLElement, session: string | null) =>
    original === surface() && getTarget().session === session;

  const pressed = (event: KeyboardEvent) => {
    const element = surface();
    if (!element || event.isComposing) return;
    if (modifierKeys[event.code])
      modifiers.set(event.code, modifierKeys[event.code]);
    const shortcut =
      !event.altKey &&
      (((event.ctrlKey || event.metaKey) && event.code === "KeyV") ||
        (event.shiftKey && event.code === "Insert"));
    if (!shortcut) return;
    // Leave the browser default intact so it delivers a trusted paste event,
    // including on HTTP. Keep the viewer from forwarding an early Ctrl+V.
    event.stopImmediatePropagation();
    const target = getTarget();
    for (const key of modifiers.values()) target.release(key);
    modifiers.clear();
    revision++;
    window.clearTimeout(pending);
    pending = window.setTimeout(() => {
      if (valid(element, target.session)) target.strokes(PASTE_KEYS);
    }, 350);
  };
  const released = (event: KeyboardEvent) => {
    modifiers.delete(event.code);
  };
  const clear = () => {
    revision++;
    modifiers.clear();
    window.clearTimeout(pending);
  };
  const paste = (event: ClipboardEvent) => {
    const element = surface();
    if (!element || !event.clipboardData?.types.includes("text/plain")) return;
    event.stopImmediatePropagation();
    event.preventDefault();
    window.clearTimeout(pending);
    const target = getTarget();
    const version = ++revision;
    const text = event.clipboardData.getData("text/plain");
    if (text)
      pasteIntoRemote(text, target.write, (keys) => {
        if (version === revision && valid(element, target.session))
          target.strokes(keys);
      });
  };
  window.addEventListener("keydown", pressed, true);
  window.addEventListener("keyup", released, true);
  window.addEventListener("paste", paste, true);
  window.addEventListener("blur", clear);
  return () => {
    clear();
    window.removeEventListener("keydown", pressed, true);
    window.removeEventListener("keyup", released, true);
    window.removeEventListener("paste", paste, true);
    window.removeEventListener("blur", clear);
  };
}

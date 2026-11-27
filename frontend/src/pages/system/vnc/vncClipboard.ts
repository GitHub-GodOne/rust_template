import type RFB from "@novnc/novnc";
import { textStrokes } from "./vncInput";

// noVNC 1.7 does not expose extended clipboard negotiation in its public
// capabilities. Mirror the two flags checked by RFB.clipboardPasteFrom().
type ClipboardPeer = Pick<RFB, "clipboardPasteFrom" | "sendKey"> & {
  _clipboardServerCapabilitiesFormats?: Record<number, boolean>;
  _clipboardServerCapabilitiesActions?: Record<number, boolean>;
};

export function sendVncClipboard(
  peer: ClipboardPeer,
  text: string,
  paste: boolean,
) {
  const extended =
    peer._clipboardServerCapabilitiesFormats?.[1] &&
    peer._clipboardServerCapabilitiesActions?.[1 << 27];
  if (extended || !/[\u0100-\u{10ffff}]/u.test(text)) {
    peer.clipboardPasteFrom(text);
    return "copied";
  }
  // Only direct paste can use the focused control. Never turn a newline
  // or tab in clipboard data into a remote submit or focus change.
  if (
    !paste ||
    Array.from(text).some((ch) => ch.charCodeAt(0) < 32 || ch === "\x7f")
  )
    return "unsupported";
  for (const stroke of textStrokes(text))
    peer.sendKey(stroke.keysym, stroke.code);
  return "typed";
}

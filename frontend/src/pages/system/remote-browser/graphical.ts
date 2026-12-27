import { VncConnection } from "../vnc/VncConnection";
import { bindRemoteKeyboard } from "../vnc/remoteKeyboard";
import { KEYS, textStrokes } from "../vnc/vncInput";

// The server hands off a private connection over the existing viewer ticket.
export function attachDisplay(
  host: HTMLElement,
  field: HTMLTextAreaElement,
  socket: WebSocket,
  target: string,
  ready: () => void,
  closed: () => void,
) {
  const peer = new VncConnection(host, socket);
  peer.showDotCursor = true;
  peer.focusOnClick = !window.matchMedia("(pointer:coarse)").matches;
  let active = true;
  const unbind = bindRemoteKeyboard(
    field,
    (text) => {
      for (const key of textStrokes(text)) peer.sendKey(key.keysym, key.code);
    },
    (key) => peer.sendKey(key.keysym, key.code),
  );
  peer.addEventListener("connect", () => {
    if (!active) return;
    ready();
    if (target) {
      // Pass the initial URL through user input. It never enters process args.
      peer.sendKey(KEYS.ctrl.keysym, KEYS.ctrl.code, true);
      peer.sendKey(0x6c, "KeyL");
      peer.sendKey(KEYS.ctrl.keysym, KEYS.ctrl.code, false);
      for (const key of textStrokes(target)) peer.sendKey(key.keysym, key.code);
      peer.sendKey(KEYS.enter.keysym, KEYS.enter.code);
    }
  });
  peer.addEventListener("disconnect", () => {
    if (active) closed();
  });
  socket.send("display_ready");
  return {
    peer,
    release: () => {
      active = false;
      unbind();
      peer.disconnect();
    },
  };
}

import { useMemo, useSyncExternalStore } from "react";

const prefix = "gpt-images:im-draft:";
const updates = new EventTarget();
const memoryOnly = new Map<string, string>();
let subscribers = 0;

function onStorage(event: StorageEvent) {
  if (event.storageArea !== window.localStorage) return;
  if (event.key === null) {
    memoryOnly.clear();
    updates.dispatchEvent(new Event("clear"));
  } else if (event.key.startsWith(prefix)) {
    memoryOnly.delete(event.key);
    updates.dispatchEvent(new Event(event.key));
  }
}

/** Each conversation writes its own entry, so editing one chat cannot overwrite another. */
export function conversationDraft(viewer: number, conversation: number) {
  const key = prefix + viewer + ":" + conversation;
  function read() {
    if (memoryOnly.has(key)) return memoryOnly.get(key)!;
    try {
      return window.localStorage.getItem(key) ?? "";
    } catch {
      return "";
    }
  }
  function write(text: string) {
    try {
      if (text) window.localStorage.setItem(key, text);
      else window.localStorage.removeItem(key);
      memoryOnly.delete(key);
    } catch {
      memoryOnly.set(key, text);
    }
    updates.dispatchEvent(new Event(key));
  }
  return {
    read,
    write,
    clearSent(sent: string) {
      if (read() === sent) write("");
    },
    subscribe(listener: () => void) {
      if (subscribers++ === 0) window.addEventListener("storage", onStorage);
      updates.addEventListener(key, listener);
      updates.addEventListener("clear", listener);
      return () => {
        if (--subscribers === 0)
          window.removeEventListener("storage", onStorage);
        updates.removeEventListener(key, listener);
        updates.removeEventListener("clear", listener);
      };
    },
  };
}

export function useConversationDraft(viewer: number, conversation: number) {
  const channel = useMemo(
    () => conversationDraft(viewer, conversation),
    [viewer, conversation],
  );
  const text = useSyncExternalStore(channel.subscribe, channel.read, () => "");
  return { text, write: channel.write, clearSent: channel.clearSent };
}

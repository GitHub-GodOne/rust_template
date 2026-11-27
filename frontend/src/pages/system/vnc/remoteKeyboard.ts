import { KEYS, type KeyStroke } from "./vncInput";

/** An editable character lets soft keyboards delete even after a commit. */
const marker = "\u200b";

export function bindRemoteKeyboard(
  field: HTMLTextAreaElement,
  character: (value: string) => void,
  stroke: (value: KeyStroke) => void,
) {
  let composing = false;
  let pending: ReturnType<typeof setTimeout> | undefined;
  const reset = () => {
    field.value = marker;
    field.setSelectionRange(1, 1);
  };
  const flush = (committed = "") => {
    clearTimeout(pending);
    pending = undefined;
    const text = field.value.startsWith(marker)
      ? field.value.slice(1)
      : field.value;
    reset();
    for (const value of text || committed) character(value);
  };
  const input = (event: Event) => {
    const edit = event as InputEvent;
    if (composing || edit.isComposing) return;
    if (
      edit.inputType === "deleteContentBackward" ||
      edit.inputType === "deleteContentForward"
    ) {
      reset();
      stroke(
        edit.inputType === "deleteContentBackward"
          ? KEYS.backspace
          : KEYS.delete,
      );
    } else {
      flush();
    }
  };
  const start = () => {
    if (pending !== undefined) flush();
    composing = true;
  };
  const end = (event: CompositionEvent) => {
    composing = false;
    if (!event.data) {
      reset();
      return;
    }
    // Some keyboards fire the final input after compositionend, others before
    // it. Drain the DOM value once, after the browser has applied the commit.
    pending = setTimeout(() => flush(event.data), 0);
  };
  const keys: Record<string, KeyStroke> = {
    Enter: KEYS.enter,
    Tab: KEYS.tab,
    Escape: KEYS.escape,
    Backspace: KEYS.backspace,
    Delete: KEYS.delete,
  };
  const keydown = (event: KeyboardEvent) => {
    if (composing || event.isComposing || event.keyCode === 229) return;
    const key = keys[event.key];
    if (key) {
      if (pending !== undefined) flush();
      event.preventDefault();
      event.stopPropagation();
      stroke(key);
    }
  };
  reset();
  field.addEventListener("input", input);
  field.addEventListener("keydown", keydown);
  field.addEventListener("compositionstart", start);
  field.addEventListener("compositionend", end);
  return () => {
    clearTimeout(pending);
    field.removeEventListener("input", input);
    field.removeEventListener("keydown", keydown);
    field.removeEventListener("compositionstart", start);
    field.removeEventListener("compositionend", end);
  };
}

import { type RefObject, useLayoutEffect, useRef } from "react";
import { bindRemoteKeyboard } from "./remoteKeyboard";
import type { KeyStroke } from "./vncInput";

export function RemoteKeyboardInput({
  inputRef,
  label,
  onCharacter,
  onStrokes,
}: {
  inputRef: RefObject<HTMLTextAreaElement>;
  label: string;
  onCharacter: (value: string) => void;
  onStrokes: (keys: KeyStroke[]) => void;
}) {
  const handlers = useRef({ onCharacter, onStrokes });
  useLayoutEffect(() => {
    handlers.current = { onCharacter, onStrokes };
  }, [onCharacter, onStrokes]);
  useLayoutEffect(() => {
    if (inputRef.current)
      return bindRemoteKeyboard(
        inputRef.current,
        (value) => handlers.current.onCharacter(value),
        (key) => handlers.current.onStrokes([key]),
      );
  }, [inputRef]);
  return (
    <textarea
      ref={inputRef}
      aria-label={label}
      className="vnc-mobile-keyboard-input"
      rows={1}
      tabIndex={-1}
      inputMode="text"
      autoCapitalize="none"
      autoCorrect="off"
      autoComplete="off"
      spellCheck={false}
    />
  );
}

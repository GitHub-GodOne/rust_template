import { useEffect, useLayoutEffect, useRef } from "react";
import { type PasteTarget, listenForRemotePaste } from "./remoteClipboard";

export function useRemotePaste(target: PasteTarget) {
  const latest = useRef(target);
  useLayoutEffect(() => {
    latest.current = target;
  });
  useEffect(() => listenForRemotePaste(() => latest.current), []);
}

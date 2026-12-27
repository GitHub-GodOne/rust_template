import type { RefObject } from "react";
import { usePaneDivider } from "../../../components/usePaneDivider";

export function ConversationDivider({
  root,
  user,
}: { root: RefObject<HTMLDivElement>; user: string }) {
  return usePaneDivider(root, user, "im").divider;
}

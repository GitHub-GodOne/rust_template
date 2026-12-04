import type { ComponentType } from "react";
import type { LucideIcon } from "lucide-react";
import type { ArchiveEntry, Article, JournalData } from "../data";

export interface BlogTheme {
  Home: ComponentType<{ data: JournalData }>;
  Archive: ComponentType<{ rows: ArchiveEntry[] }>;
  Article: ComponentType<{ article: Article }>;
  Mark: LucideIcon;
  imprint: string;
}

const modules = import.meta.glob<BlogTheme>("./*.tsx", {
  eager: true,
  import: "default",
});
export const themes: Record<string, BlogTheme> = Object.fromEntries(
  Object.entries(modules).map(([path, theme]) => [
    path.slice(2, -4).toLowerCase(),
    theme,
  ]),
);

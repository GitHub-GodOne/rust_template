import LinkifyIt from "linkify-it";

const scanner = new LinkifyIt({ fuzzyEmail: false }).tlds(
  ["app", "dev", "blog", "ink", "top", "asia"],
  true,
);

/** Positions use the original UTF-16 offsets so all surrounding text is preserved. */
export function messageLinks(content: string) {
  // Chinese punctuation and prose directly before a URL delimit pasted links.
  // Replace delimiters with equal-length spaces to leave Unicode paths intact.
  const scan = content.replace(
    /[，。；！？、：“”‘’（）【】《》]|\p{Script=Han}(?=https?:\/\/|www\.)/giu,
    (character) => " ".repeat(character.length),
  );
  return (scanner.match(scan) ?? []).flatMap((match) => {
    if (match.schema && match.schema !== "http:" && match.schema !== "https:")
      return [];
    const label = content.slice(match.index, match.lastIndex);
    const href = match.schema ? label : `https://${label}`;
    try {
      const url = new URL(href);
      return url.protocol === "http:" || url.protocol === "https:"
        ? [{ start: match.index, end: match.lastIndex, href: url.href }]
        : [];
    } catch {
      return [];
    }
  });
}

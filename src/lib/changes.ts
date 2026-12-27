// What is new. The changelog comes with every version, so it can be read without the internet. GitHub tells the same
// about the next one.

import changelog from "../../CHANGELOG.md?raw";

export interface Part {
  title: string;
  items: string[];
}
export interface Changes {
  version: string;
  /** "2026-12-27" */
  date: string;
  parts: Part[];
}

/** Headings, and the points below them. What stands between is for GitHub. */
export function partsOf(text: string): Part[] {
  const parts: Part[] = [];
  for (const line of text.replace(/(\p{L})'(\p{L})/gu, "$1’$2").split(/\r?\n/)) {
    const heading = line.match(/^### +(.+)/);
    const item = line.match(/^[-*] +(.+)/);
    if (heading) parts.push({ title: heading[1].trim(), items: [] });
    else if (item) (parts[parts.length - 1] ?? parts[parts.push({ title: "", items: [] }) - 1]).items.push(item[1].trim());
    // A point that goes on.
    else if (/^ +\S/.test(line)) {
      const items = parts[parts.length - 1]?.items;
      if (items?.length) items[items.length - 1] += ` ${line.trim()}`;
    }
  }
  return parts.filter((p) => p.items.length);
}

let all: Changes[] | undefined;
/** Every version there was, the newest first. */
export const changes = (): Changes[] =>
  (all ??= changelog
    .split(/^## /m)
    .slice(1)
    .flatMap((text) => {
      const about = text.match(/^\[([^\]]+)\] - (\d{4}-\d{2}-\d{2})/);
      return about ? [{ version: about[1], date: about[2], parts: partsOf(text) }] : [];
    }));

/** A text with *names*, `what to type` and [links](…) in it. */
export type Piece = { text: string; is?: "name" | "code" };
export const piecesOf = (text: string): Piece[] =>
  text
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .split(/(\*[^*]+\*|`[^`]+`)/)
    .filter(Boolean)
    .map((t) => (/^\*.+\*$/.test(t) ? { text: t.slice(1, -1), is: "name" } : /^`.+`$/.test(t) ? { text: t.slice(1, -1), is: "code" } : { text: t }));

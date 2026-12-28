// What a model answered: plain text, and marks that lead to where it was said.

import type { ReactNode } from "react";
import { clock } from "../lib/format";
import { firstOf } from "./ui";

export interface Ref {
  /** When it was said, in seconds. Nothing: the whole of it is meant. */
  at: number | null;
  title: string;
  /** Which meeting it was, where there are several. */
  mark?: ReactNode;
  go: () => void;
}
const MARKS = /((?:\s*\[\d+(?:[,–-]\s*\d+)*\])+)/g;

/** `refOf`: what `[12]` stands for. `big`: its first sentence is the answer, the rest explains it. */
export function Answer({ text, refOf, big }: { text: string; refOf: (n: number) => Ref | null; big?: boolean }) {
  const plain = text.replace(/\*\*(.+?)\*\*/g, "$1").replace(/^#+\s+/gm, "");
  const linked = (line: string): ReactNode[] =>
    line.split(MARKS).map((part, i) => {
      if (i % 2 === 0) return part;
      const all = [...new Set([...part.matchAll(/\d+/g)].map((n) => Number(n[0])))];
      return all
        .map((n) => ({ n, ref: refOf(n) }))
        .filter((x) => x.ref)
        .slice(0, 3)
        .map(({ n, ref }) => (
          <button key={`${i}:${n}`} type="button" title={ref!.title} className="ref" aria-label={ref!.title} onClick={ref!.go}>
            {ref!.mark}
            {ref!.at !== null && clock(ref!.at)}
          </button>
        ));
    });
  const lines = plain.split("\n");
  const first = lines.findIndex((l) => l.trim());
  return (
    <>
      {lines.map((line, i) => {
        if (!line.trim()) return null;
        const item = /^\s*(?:[-*•]|(\d+)\.)\s+/.exec(line);
        const [head, rest] = big && i === first && !item ? firstOf(line) : ["", line];
        // A long letter has no headline.
        const short = head && head.length < 170;
        return (
          <p key={i} className={item ? "item" : undefined} data-n={item?.[1]}>
            {short ? (
              <>
                <b>{linked(head)}</b> {linked(rest)}
              </>
            ) : (
              linked(item ? line.slice(item[0].length) : line)
            )}
          </p>
        );
      })}
    </>
  );
}

/** Without the marks, for other apps. */
export const withoutMarks = (answer: string) => answer.replace(/\s*\[\d+(?:[,–-]\s*\d+)*\]/g, "");

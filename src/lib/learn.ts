// A name that somebody put right is remembered: from then on it is heard and spelled like that.

import type { Settings } from "./api";

const bare = (s: string) => s.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "");
/** What was changed in a text, if it was only a word or two. */
export function fixIn(was: string, now: string): { from: string; to: string } | null {
  const [a, b] = [was.split(" "), now.split(" ")];
  let i = 0;
  let j = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  while (j < a.length - i && j < b.length - i && a[a.length - 1 - j] === b[b.length - 1 - j]) j++;
  const [x, y] = [a.slice(i, a.length - j), b.slice(i, b.length - j)];
  if (!x.length || !y.length || x.length > 3 || y.length > 3) return null;
  const [from, to] = [bare(x.join(" ")), bare(y.join(" "))];
  return from && to && from !== to ? { from, to } : null;
}
/** A name begins with a capital, or has one in it. */
export const isName = (word: string) => /\p{Lu}/u.test(word);

const listOf = (text: string) => text.split(/[,;\n]/).map((t) => t.trim()).filter(Boolean);
export const knows = (s: Settings, word: string) => listOf(s.dictation.vocabulary).some((w) => w.toLowerCase() === word.toLowerCase());
export function learn(s: Settings, word: string, was: string) {
  if (!knows(s, word)) s.dictation.vocabulary = [...listOf(s.dictation.vocabulary), word].join(", ");
  s.dictation.learned = [...s.dictation.learned.filter((l) => l.word !== word), { word, was }];
}
export function unlearn(s: Settings, word: string) {
  s.dictation.vocabulary = listOf(s.dictation.vocabulary).filter((w) => w !== word).join(", ");
  s.dictation.learned = s.dictation.learned.filter((l) => l.word !== word);
}

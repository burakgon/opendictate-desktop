// Finding something on a page, and showing where it is.

import { useEffect, useRef, type ReactNode } from "react";
import { isEnter } from "../lib/keys";
import { Close, Search } from "./icons";

/** Sent when the user wants to find something. A page that has a field for it takes the event;
 *  otherwise the whole window is searched. */
export const FIND = "od-find";
export const askToFind = () => window.dispatchEvent(new Event(FIND, { cancelable: true }));

/** A field to search in what is on the page. */
export function Find({ value, onChange, placeholder, at, onEnter, onClose }: { value: string; onChange: (v: string) => void; placeholder: string; /** Which of how many places is shown. */ at?: ReactNode; onEnter?: (back: boolean) => void; onClose: () => void }) {
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    field.current?.focus();
    const find = (e: Event) => {
      e.preventDefault();
      field.current?.select();
      field.current?.focus();
    };
    window.addEventListener(FIND, find, true);
    return () => window.removeEventListener(FIND, find, true);
  }, []);
  return (
    <label className="finds">
      <Search />
      <input
        ref={field}
        type="text"
        value={value}
        placeholder={placeholder}
        aria-label={placeholder}
        spellCheck={false}
        autoComplete="off"
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            onClose();
          } else if (isEnter(e)) onEnter?.(e.shiftKey);
        }}
      />
      {at && <output>{at}</output>}
      <button type="button" aria-label="Close" onClick={onClose}>
        <Close size={14} />
      </button>
    </label>
  );
}

const escaped = (w: string) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
/** The parts of a text, and which of them were looked for. */
export function marked(text: string, words: string[]): { text: string; is: boolean }[] {
  if (!words.length) return [{ text, is: false }];
  return text
    .split(new RegExp(`(${words.map(escaped).join("|")})`, "giu"))
    .map((t, i) => ({ text: t, is: i % 2 === 1 }))
    .filter((p) => p.text);
}
export const wordsOf = (query: string) => query.trim().split(/\s+/).filter(Boolean);

/** The text with what was searched for marked in it. */
export function Marked({ text, words }: { text: string; words: string[] }) {
  return <>{marked(text, words).map((p, i) => (p.is ? <mark key={i}>{p.text}</mark> : p.text))}</>;
}

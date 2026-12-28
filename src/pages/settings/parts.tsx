// What the pages of the settings are made of. Each setting is described once: the page shows it,
// and the search finds it.

import { AnimatePresence, motion } from "motion/react";
import { isValidElement, useEffect, useRef, useState, type ReactNode } from "react";
import { Down, Info } from "../../components/icons";
import { Fits, Tells } from "../../components/parts";
import { Area, cx } from "../../components/ui";
import type { Local, ModelRef, Settings, SystemStatus } from "../../lib/api";
import { useLocal } from "../../lib/live";
import type { Tab } from "../../lib/nav";
import { useStore, useUsable } from "../../lib/store";

/** What there is to know when a setting is drawn. */
export interface World {
  settings: Settings;
  update: (change: (s: Settings) => void) => void;
  system: SystemStatus | null;
  /** As the backend calls it, for the names of keys. */
  os: string | undefined;
  usable: (model: Partial<ModelRef>) => boolean;
  local: Local;
}

export function useWorld(): World {
  const { settings, update, system } = useStore();
  const usable = useUsable();
  const local = useLocal();
  return { settings, update, system, os: system?.environment.os, usable, local };
}

export type Of<T> = T | ((w: World) => T);
export const of = <T,>(x: Of<T>, w: World): T => (typeof x === "function" ? (x as (w: World) => T)(w) : x);

export interface Row {
  /** Left out where the heading above says it. */
  name?: Of<string>;
  /** What the search shows instead. */
  title?: string;
  /** A sentence below it, where it can't do without one. */
  hint?: Of<ReactNode>;
  /** What it is good for, for those who ask. It stands behind a small sign. */
  why?: Of<string>;
  /** A picture before it. */
  before?: ReactNode;
  /** The whole row is a switch: whether it is on, and what turns it. */
  on?: (w: World) => boolean;
  turn?: (w: World, on: boolean) => void;
  control?: (w: World) => ReactNode;
  /** What needs the whole width. */
  below?: (w: World) => ReactNode;
  /** `below` is unfolded with a click. */
  fold?: boolean;
  when?: (w: World) => boolean;
  /** It can't be used at the moment. */
  off?: (w: World) => boolean;
  /** What else people call it. */
  words?: string;
  /** What can be chosen, for the search. */
  options?: string[];
}
export interface CardOf {
  title?: Of<string>;
  /** Below the card. */
  note?: Of<ReactNode>;
  /** The rows aren't in a card: each of them looks as it wants to. */
  bare?: boolean;
  rows: Record<string, Row>;
}
export interface PageOf {
  tab: Tab;
  intro?: Of<ReactNode>;
  /** What needs the user. */
  notices?: () => ReactNode;
  cards: CardOf[];
  /** What is needed less often, and what that is called. */
  rare?: CardOf[];
  more?: string;
  /** Somebody looked for this row: whatever it lies in is opened. */
  finds?: (id: string) => unknown;
}

export const shown = (row: Row, w: World) => !row.when || row.when(w);

/** The words in a piece of a page. */
export function plain(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(plain).join(" ");
  return isValidElement<{ children?: ReactNode }>(node) ? plain(node.props.children) : "";
}

/** One setting. `here`: the user looked for it. */
export function Line({ id, row, here }: { id: string; row: Row; here: boolean }) {
  const w = useWorld();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!here) return;
    setOpen(true);
    // Once what it lies in has been unfolded.
    const wait = window.setTimeout(() => box.current?.scrollIntoView({ block: "center" }), 60);
    return () => window.clearTimeout(wait);
  }, [here]);

  const name = row.name && of(row.name, w);
  const hint = row.hint && of(row.hint, w);
  const why = row.why && of(row.why, w);
  const off = row.off?.(w);
  const below = row.below?.(w);
  const says = (
    <span className="says">
      {name && (
        <b>
          {name}
          {why && (
            <Tells text={why} at="wide">
              <Info size={13} />
            </Tells>
          )}
        </b>
      )}
      {hint && <span className="p">{hint}</span>}
    </span>
  );
  const on = row.on?.(w);
  return (
    <div ref={box} data-row={id} className={cx("set", here && "flash", off && "off")}>
      {row.turn ? (
        <button type="button" role="switch" aria-checked={on} aria-description={why || undefined} disabled={off} className="line-of turn" onClick={() => row.turn!(w, !on)}>
          {says}
          <span className={cx("switch", on && "on")}>
            <i />
          </span>
        </button>
      ) : row.fold ? (
        <button type="button" className="line-of turn opens-it" aria-description={why || undefined} aria-expanded={open} onClick={() => setOpen(!open)}>
          {says}
          <Down size={14} />
        </button>
      ) : (
        (name || row.control) && (
          <div className="line-of">
            {row.before}
            {says}
            {row.control && <div className="does">{row.control(w)}</div>}
          </div>
        )
      )}
      {below && (row.fold ? <Unfolds open={open}>{below}</Unfolds> : below)}
    </div>
  );
}

/** What comes and goes below something. */
export function Unfolds({ open, children }: { open: boolean; children: ReactNode }) {
  return (
    <Fits>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, transition: { duration: 0.08 } }} transition={{ duration: 0.22 }}>
            {children}
          </motion.div>
        )}
      </AnimatePresence>
    </Fits>
  );
}

/** Instructions for a model: the built-in ones, until the user writes others. */
export function Instructions({ label, value, original, onChange }: { label: string; value: string; original: string; onChange: (v: string) => void }) {
  return (
    <div className="writes-in">
      <Area minRows={4} aria-label={label} value={value || original} onChange={(e) => onChange(e.target.value === original ? "" : e.target.value)} />
      {value && (
        <button type="button" className="text-button" onClick={() => onChange("")}>
          Back to the original
        </button>
      )}
    </div>
  );
}

/** Something to type into another program. */
export const Code = ({ children }: { children: string }) => <code className="selectable">{children}</code>;

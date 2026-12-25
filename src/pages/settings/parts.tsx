// What the pages of the settings are made of. Each setting is described once: the page shows it,
// and the search in the sidebar finds it.

import { isValidElement, useEffect, useRef, useState, type ReactNode } from "react";
import { Close, Down } from "../../components/icons";
import { Area, Button, cx, IconButton, Text } from "../../components/ui";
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
  hint?: Of<ReactNode>;
  control?: (w: World) => ReactNode;
  /** What needs the whole width. */
  below?: (w: World) => ReactNode;
  /** `below` is unfolded with a click. */
  fold?: boolean;
  /** The control takes all the room there is. */
  wide?: boolean;
  when?: (w: World) => boolean;
  /** What else people call it. */
  words?: string;
  /** What can be chosen, for the search. */
  options?: string[];
}

export interface PageOf {
  tab: Tab;
  name: string;
  /** What is set on it, in a few words. */
  state: (w: World) => string;
  /** What the page is about, or a picture of what is set. */
  lead?: string;
  picture?: () => ReactNode;
  /** What needs the user. */
  notices?: () => ReactNode;
  cards: { title?: Of<string>; hint?: Of<ReactNode>; rows: Record<string, Row> }[];
  rare?: Record<string, Row>;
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
    const wait = window.setTimeout(() => box.current?.scrollIntoView({ block: "center" }), 30);
    return () => window.clearTimeout(wait);
  }, [here]);

  const name = row.name && of(row.name, w);
  const hint = row.hint && of(row.hint, w);
  const control = row.control?.(w);
  const below = row.below?.(w);
  const words = (
    <div>
      {name && <b>{name}</b>}
      {hint && <p>{hint}</p>}
    </div>
  );
  return (
    <div ref={box} data-row={id} className={cx("set", row.wide && "wide", here && "here")}>
      {row.fold ? (
        <button type="button" className="opener" aria-expanded={open} onClick={() => setOpen(!open)}>
          {words}
          <Down />
        </button>
      ) : (
        (name || control) && (
          <>
            {words}
            <div className="control">{control}</div>
          </>
        )
      )}
      {below && <Below open={!row.fold || open}>{below}</Below>}
    </div>
  );
}

export function Below({ open, children }: { open: boolean; children: ReactNode }) {
  return (
    <div className="below" data-open={open} inert={!open}>
      <div>{children}</div>
    </div>
  );
}

/** Pairs that can be written into, one below the other. */
export function Pairs<T>({
  list,
  get,
  set,
  names,
  add,
  onAdd,
  onRemove,
  long,
}: {
  list: T[];
  get: (item: T) => [string, string];
  /** Writes `value` into the first or the second field of the item at `i`. */
  set: (i: number, which: 0 | 1, value: string) => void;
  names: [string, string];
  add: string;
  onAdd: () => void;
  onRemove: (i: number) => void;
  /** The second one takes more than a line. */
  long?: boolean;
}) {
  const box = useRef<HTMLDivElement>(null);
  const count = useRef(list.length);
  // Whoever adds one wants to write into it.
  useEffect(() => {
    if (list.length > count.current) box.current?.querySelector<HTMLElement>("div:last-of-type input")?.focus();
    count.current = list.length;
  }, [list.length]);
  return (
    <div ref={box} className="pairs">
      {list.map((item, i) => {
        const [a, b] = get(item);
        return (
          <div key={i}>
            <Text className="line" value={a} placeholder={names[0]} aria-label={names[0]} onChange={(e) => set(i, 0, e.target.value)} />
            {long ? (
              <Area className="line" minRows={1} value={b} placeholder={names[1]} aria-label={names[1]} onChange={(e) => set(i, 1, e.target.value)} />
            ) : (
              <Text className="line" value={b} placeholder={names[1]} aria-label={names[1]} onChange={(e) => set(i, 1, e.target.value)} />
            )}
            <IconButton className="less" label="Remove" onClick={() => onRemove(i)}>
              <Close />
            </IconButton>
          </div>
        );
      })}
      <Button onClick={onAdd}>{add}</Button>
    </div>
  );
}

/** Instructions for a model: the built-in ones, until the user writes others. */
export function Instructions({ label, value, original, onChange }: { label: string; value: string; original: string; onChange: (v: string) => void }) {
  return (
    <>
      <Area minRows={4} aria-label={label} value={value || original} onChange={(e) => onChange(e.target.value === original ? "" : e.target.value)} />
      {value && (
        <p>
          <Button onClick={() => onChange("")}>Back to the original</Button>
        </p>
      )}
    </>
  );
}

/** Something to type into another program. */
export const Code = ({ children }: { children: string }) => <code className="selectable">{children}</code>;

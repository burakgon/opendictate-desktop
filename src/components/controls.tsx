// What settings are made of. Whatever is switched on is lit.

import { AnimatePresence, motion } from "motion/react";
import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent as Press, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { isEnter } from "../lib/keys";
import { quick } from "../lib/move";
import { Close, Down, Plus, Tick, UpDown } from "./icons";
import { Fits, Swap } from "./parts";
import { Area, cx, IconButton, Text } from "./ui";

// Rows --------------------------------------------------------------------------------------------

export function Group({ title, note, children }: { title?: ReactNode; note?: ReactNode; children: ReactNode }) {
  return (
    <section className="group">
      {title && <h2>{title}</h2>}
      <div className="card">{children}</div>
      {note && <p className="note">{note}</p>}
    </section>
  );
}

export interface RowProps {
  name?: ReactNode;
  hint?: ReactNode;
  before?: ReactNode;
  children?: ReactNode;
  /** What stands below, over the whole width. */
  below?: ReactNode;
  className?: string;
}
export function Row({ name, hint, before, children, below, className }: RowProps) {
  return (
    <div className={cx("set", className)}>
      {(name || children) && (
        <div className="line-of">
          {before}
          {name && (
            <div className="says">
              <b>{name}</b>
              {hint && <p>{hint}</p>}
            </div>
          )}
          {children && <div className="does">{children}</div>}
        </div>
      )}
      {below}
    </div>
  );
}

/** A row that is one big switch. */
export function Toggle({ name, hint, on, set, below, disabled }: Pick<RowProps, "name" | "hint" | "below"> & { on: boolean; set: (v: boolean) => void; disabled?: boolean }) {
  return (
    <div className="set">
      <button type="button" role="switch" aria-checked={on} disabled={disabled} className="line-of turn" onClick={() => set(!on)}>
        <span className="says">
          <b>{name}</b>
          {hint && <span className="p">{hint}</span>}
        </span>
        <span className={cx("switch", on && "on")}>
          <i />
        </span>
      </button>
      {below}
    </div>
  );
}

/** What is needed less often. `open` is known outside, so that a search can unfold it. */
export function Fold({ name = "More", open, set, children }: { name?: string; open: boolean; set: (v: boolean) => void; children: ReactNode }) {
  return (
    <section className="group fold">
      <button type="button" className="more" aria-expanded={open} onClick={() => set(!open)}>
        {name} <Down size={14} />
      </button>
      <Fits>
        {open && (
          <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.25 }}>
            {children}
          </motion.div>
        )}
      </Fits>
    </section>
  );
}

// Choosing ----------------------------------------------------------------------------------------

/** One group of choices is one stop for Tab, and the arrows go from one to the next. */
export const arrows = (e: Press<HTMLElement>) => {
  const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
  if (!by) return;
  const all = [...e.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]:not(:disabled)')];
  const at = all.indexOf(document.activeElement as HTMLElement);
  if (at < 0) return;
  e.preventDefault();
  e.stopPropagation();
  const next = all[(at + by + all.length) % all.length];
  next.focus();
  next.click();
};

export interface Option<T extends string = string> {
  value: T;
  name: string;
  /** What it is good for. */
  hint?: string;
  /** Whose it is. Those of one group stand together. */
  group?: string;
  mark?: ReactNode;
}
export type Some<T extends string> = (T | Option<T>)[];
const optionsOf = <T extends string>(some: Some<T>): Option<T>[] => some.map((o) => (typeof o === "string" ? { value: o, name: o } : o));

export function Segments<T extends string>({ label, value, set, options, disabled }: { label: string; value: T; set: (v: T) => void; options: Some<T>; disabled?: boolean }) {
  const id = useId();
  return (
    <div className="tabs segments" role="radiogroup" aria-label={label} onKeyDown={arrows}>
      {optionsOf(options).map((o) => (
        <button key={o.value} type="button" role="radio" disabled={disabled} aria-checked={o.value === value} tabIndex={o.value === value ? 0 : -1} className={cx(o.value === value && "on")} onClick={() => set(o.value)}>
          {o.value === value && <motion.span layoutId={id} className="glide" transition={quick} />}
          <span>{o.name}</span>
        </button>
      ))}
    </div>
  );
}

/** The list lies over the button so that what is chosen stays where it was. */
function Pop<T extends string>({ at, close, options, value, set }: { at: DOMRect; close: () => void; options: Option<T>[]; value: T; set: (v: T) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const chosen = Math.max(0, options.findIndex((o) => o.value === value));
  const [place, setPlace] = useState<CSSProperties>({ visibility: "hidden" });
  useLayoutEffect(() => {
    const el = box.current!;
    const [w, h] = [el.offsetWidth, el.offsetHeight];
    const all = [...el.querySelectorAll<HTMLElement>("button")];
    const top = Math.max(10, Math.min(innerHeight - h - 10, at.top + at.height / 2 - all[chosen].offsetTop - all[chosen].offsetHeight / 2));
    const left = Math.max(10, Math.min(innerWidth - w - 10, at.right - w + 4));
    setPlace({ top, left, transformOrigin: `calc(100% - 20px) ${at.top + at.height / 2 - top}px` });
    const out = (e: Event) => !el.contains(e.target as Node) && close();
    let typed = "";
    let clear = 0;
    const key = (e: KeyboardEvent) => {
      const now = all.indexOf(document.activeElement as HTMLElement);
      const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
      if (e.key === "Escape" || e.key === "Tab") {
        e.preventDefault();
        close();
      } else if (by) {
        e.preventDefault();
        all[(now + by + all.length) % all.length].focus();
      } else if (e.key.length === 1 && e.key !== " " && !e.metaKey && !e.ctrlKey) {
        typed += e.key.toLowerCase();
        window.clearTimeout(clear);
        clear = window.setTimeout(() => (typed = ""), 600);
        all.find((b) => b.dataset.name!.startsWith(typed))?.focus();
      }
      e.stopPropagation();
    };
    window.addEventListener("pointerdown", out, true);
    window.addEventListener("wheel", out, true);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("pointerdown", out, true);
      window.removeEventListener("wheel", out, true);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", key, true);
    };
  }, []);
  // What is hidden can't have the focus.
  const placed = place.top !== undefined;
  useEffect(() => {
    if (!placed) return;
    const own = box.current?.querySelectorAll<HTMLElement>("button")[chosen];
    own?.focus({ preventScroll: true });
    own?.scrollIntoView({ block: "nearest" });
  }, [placed]);
  return (
    <motion.div ref={box} className="sheet pop" role="listbox" style={place} initial={{ opacity: 0, scale: 0.96 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, transition: { duration: 0.1 } }} transition={{ ...quick, opacity: { duration: 0.08 } }}>
      {options.map((o, i) => (
        <Fragment key={o.value}>
          {o.group && o.group !== options[i - 1]?.group && (
            <p className="group-of">
              {o.mark} {o.group}
            </p>
          )}
          <button
            type="button"
            role="option"
            data-name={o.name.toLowerCase()}
            className={cx(!o.group && !!options[i - 1]?.group && "alone")}
            aria-selected={o.value === value}
            onPointerMove={(e) => document.activeElement !== e.currentTarget && e.currentTarget.focus({ preventScroll: true })}
            onClick={() => {
              set(o.value);
              close();
            }}
          >
            <span className="ticks">{o.value === value && <Tick size={14} />}</span>
            {o.name}
            {o.hint && <small>{o.hint}</small>}
          </button>
        </Fragment>
      ))}
    </motion.div>
  );
}
export function Pick<T extends string>({ label, value, options: some, set, disabled }: { label: string; value: T; options: Some<T>; set: (v: T) => void; disabled?: boolean }) {
  const options = optionsOf(some);
  const now = options.find((o) => o.value === value) ?? { value, name: value || "Choose…" };
  const [at, setAt] = useState<DOMRect | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  const close = () => {
    setAt(null);
    button.current?.focus({ preventScroll: true });
  };
  return (
    <>
      <button ref={button} type="button" className={cx("pick", !!at && "on")} disabled={disabled || !options.length} aria-label={`${label}: ${now.name}`} aria-haspopup="listbox" aria-expanded={!!at} onClick={(e) => setAt(e.currentTarget.getBoundingClientRect())}>
        {now.mark}
        <Swap text={now.name} />
        <UpDown size={13} />
      </button>
      {createPortal(
        <AnimatePresence>{at && <Pop at={at} close={close} options={options} value={value} set={set} />}</AnimatePresence>,
        // Nothing outside a dialog can be reached while it is open.
        button.current?.closest("dialog") ?? document.querySelector(".win") ?? document.body,
      )}
    </>
  );
}

export function Slide({ label, value, set, shown, min = 0, max = 100, step = 5, disabled }: { label: string; value: number; set: (v: number) => void; shown: string; min?: number; max?: number; step?: number; disabled?: boolean }) {
  return (
    <span className="slide">
      <input type="range" min={min} max={max} step={step} value={value} disabled={disabled} aria-label={label} aria-valuetext={shown} style={{ "--p": (value - min) / (max - min) } as CSSProperties} onChange={(e) => set(Number(e.target.value))} />
      <small>{shown}</small>
    </span>
  );
}

// Lists ------------------------------------------------------------------------------------------

/** Words, one after the other. Enter adds one, and going back in an empty field takes the last one
 *  away. */
export function Words({ label, list, set, placeholder }: { label: string; list: string[]; set: (v: string[]) => void; placeholder: string }) {
  const [text, setText] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const add = () => {
    // Several can be pasted at once.
    const fresh = text
      .split(/[,;\n]/)
      .map((w) => w.trim())
      .filter((w, i, all) => w && !list.includes(w) && all.indexOf(w) === i);
    if (fresh.length) set([...list, ...fresh]);
    setText("");
  };
  return (
    <div className="chips" onClick={(e) => e.target === e.currentTarget && input.current?.focus()}>
      <AnimatePresence mode="popLayout" initial={false}>
        {list.map((w) => (
          <motion.span key={w} layout className="chip" initial={{ opacity: 0, scale: 0.7 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.7, transition: { duration: 0.12 } }} transition={quick}>
            {w}
            <button type="button" aria-label={`Remove ${w}`} onClick={() => set(list.filter((x) => x !== w))}>
              <Close size={12} />
            </button>
          </motion.span>
        ))}
        <motion.input
          key="input"
          layout="position"
          transition={quick}
          ref={input}
          value={text}
          aria-label={label}
          placeholder={placeholder}
          spellCheck={false}
          autoComplete="off"
          onChange={(e) => setText(e.target.value)}
          onBlur={add}
          onKeyDown={(e) => {
            if (isEnter(e) || e.key === ",") {
              e.preventDefault();
              add();
            }
            if (e.key === "Backspace" && !text && list.length) set(list.slice(0, -1));
          }}
        />
      </AnimatePresence>
    </div>
  );
}

/** What becomes what. */
export function Pairs<T>({ list, get, put, names, add, onAdd, onRemove, long }: { list: T[]; get: (item: T) => [string, string]; put: (i: number, which: 0 | 1, value: string) => void; names: [string, string]; add: string; onAdd: () => void; onRemove: (i: number) => void; /** The second one takes more than a line. */ long?: boolean }) {
  const made = useRef(false);
  // Which row is which doesn't change when one above it goes.
  const ids = useRef<number[]>([]);
  while (ids.current.length < list.length) ids.current.push(Math.random());
  ids.current.length = list.length;
  return (
    <div className={cx("pairs", long && "long")}>
      {list.length > 0 && !long && (
        <p className="heads" aria-hidden="true">
          <span>{names[0]}</span>
          <span>{names[1]}</span>
        </p>
      )}
      <AnimatePresence initial={false}>
        {list.map((item, i) => {
          const [a, b] = get(item);
          return (
            <motion.div key={ids.current[i]} className="pair" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ type: "spring", stiffness: 460, damping: 42 }}>
              <div>
                <Text aria-label={names[0]} placeholder={names[0]} value={a} autoFocus={made.current && i === list.length - 1} onChange={(e) => put(i, 0, e.target.value)} />
                {long ? (
                  <Area minRows={1} aria-label={names[1]} placeholder={names[1]} value={b} onChange={(e) => put(i, 1, e.target.value)} />
                ) : (
                  <Text className="wide" aria-label={names[1]} placeholder={names[1]} value={b} onChange={(e) => put(i, 1, e.target.value)} />
                )}
                <IconButton
                  label={`Remove ${a || "this"}`}
                  onClick={() => {
                    ids.current.splice(i, 1);
                    onRemove(i);
                  }}
                >
                  <Close size={14} />
                </IconButton>
              </div>
            </motion.div>
          );
        })}
      </AnimatePresence>
      <button
        type="button"
        className="more"
        onClick={() => {
          made.current = true;
          onAdd();
        }}
      >
        <Plus size={14} /> {add}
      </button>
    </div>
  );
}

// One of a few, side by side: the parts of a page, what a list shows, how much something thinks. Under what is chosen lies a
// drop of glass, see lib/drop.ts.

import { useLayoutEffect, useRef, type HTMLAttributes, type KeyboardEvent as Press, type PointerEvent, type ReactNode } from "react";
import { Drop } from "../lib/drop";
import { cx } from "./ui";

export interface Seat<T extends string> {
  value: T;
  name: string;
  /** Instead of its name. */
  show?: ReactNode;
  own?: HTMLAttributes<HTMLButtonElement> & { "aria-label"?: string };
}

/** `radio`: it chooses a value, and not what is shown. `even`: all are as wide as the widest. `again`: whoever chooses the
 *  same once more wants to see it once more. */
export function Switcher<T extends string>({ label, value, set, options, radio, even = true, again, disabled, className }: { label: string; value: T; set: (v: T) => void; options: Seat<T>[]; radio?: boolean; even?: boolean; again?: boolean; disabled?: boolean; className?: string }) {
  const [box, track, drop] = [useRef<HTMLDivElement>(null), useRef<HTMLSpanElement>(null), useRef<Drop>(undefined)];
  const at = options.findIndex((o) => o.value === value);
  useLayoutEffect(() => {
    const d = (drop.current = new Drop(box.current!, track.current!));
    return () => d.end();
  }, []);
  // What they are called can change, and with that where they are.
  const names = options.map((o) => o.name).join("\n");
  useLayoutEffect(() => drop.current!.measure(), [names]);
  useLayoutEffect(() => drop.current!.to(at), [at]);
  // Too many for the place there is: then only what is chosen says how it is called (`[data-tight]` in the styles).
  useLayoutEffect(() => {
    const el = box.current!;
    if (even) return;
    const fits = () => {
      el.removeAttribute("data-tight");
      el.style.width = "max-content";
      el.toggleAttribute("data-tight", el.offsetWidth > el.parentElement!.clientWidth);
      el.style.width = "";
      drop.current!.measure();
    };
    fits();
    const seen = new ResizeObserver(fits);
    seen.observe(el.parentElement!);
    return () => seen.disconnect();
  }, [names, even]);

  const x = (e: PointerEvent) => e.clientX - track.current!.getBoundingClientRect().left;
  const choose = (i: number) => options[i] && (again || options[i].value !== value) && set(options[i].value);
  const lets = (e: PointerEvent, does: boolean) => {
    if (!drop.current!.held) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    const i = drop.current!.lets();
    if (does) choose(i);
    drop.current!.to(does ? i : at);
  };
  const keys = (e: Press) => {
    const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!by || disabled) return;
    e.preventDefault();
    e.stopPropagation();
    const next = (at + by + options.length) % options.length;
    choose(next);
    (track.current!.children[next] as HTMLElement).focus({ preventScroll: true });
  };
  return (
    <div
      ref={box}
      className={cx("tabs", even && "even", className)}
      data-tauri-drag-region="false"
      role={radio ? "radiogroup" : "tablist"}
      aria-label={label}
      aria-disabled={disabled || undefined}
      onKeyDown={keys}
      onPointerDown={(e) => {
        if (e.button || disabled) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        drop.current!.takes(x(e));
      }}
      onPointerMove={(e) => drop.current!.moves(x(e))}
      onPointerUp={(e) => lets(e, true)}
      onPointerCancel={(e) => lets(e, false)}
    >
      {/* On its own: a web view on a Mac makes the glass of the system as large as all that is in what has it. */}
      <i className="base" data-lens="" aria-hidden="true" />
      <span ref={track} className="choices">
        {options.map((o, i) => (
          <button key={o.value} type="button" {...o.own} role={radio ? "radio" : "tab"} disabled={disabled} {...{ [radio ? "aria-checked" : "aria-selected"]: i === at }} tabIndex={i === at || (at < 0 && !i) ? 0 : -1} className={cx("choice", i === at && "on")} onClick={() => choose(i)}>
            {o.show ?? <span>{o.name}</span>}
          </button>
        ))}
      </span>
      <i className="drop" data-lens="drop" aria-hidden="true" />
      <span className="seen" aria-hidden="true">
        <span className="choices">
          {options.map((o, i) => (
            <span key={o.value} className={cx("choice", i === at && "on")}>
              {o.show ?? <span>{o.name}</span>}
            </span>
          ))}
        </span>
      </span>
    </div>
  );
}

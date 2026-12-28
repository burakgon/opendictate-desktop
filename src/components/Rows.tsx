// Lists of rows. The one the pointer is on is lit, and the light goes along from one to the next.

import { useRef, type PointerEvent, type ReactNode } from "react";
import { cx } from "./ui";

export function Rows({ className, children }: { className?: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const lit = useRef<HTMLElement>(null);
  const on = useRef<HTMLElement | null>(null);
  const goes = (to: HTMLElement | null) => {
    const el = lit.current!;
    if (on.current === to) return;
    if (!to) el.classList.remove("on");
    else {
      const [a, b] = [box.current!.getBoundingClientRect(), to.getBoundingClientRect()];
      // It comes where the pointer comes in. Only from row to row does it glide.
      el.classList.toggle("comes-in", !on.current);
      el.style.translate = `0 ${b.top - a.top}px`;
      el.style.height = `${b.height}px`;
      el.classList.add("on");
    }
    on.current = to;
  };
  const over = (e: PointerEvent) => e.pointerType === "mouse" && goes((e.target as Element).closest<HTMLElement>(".took:not(.open)"));
  return (
    <div ref={box} className={cx("rows", className)} onPointerOver={over} onPointerLeave={() => goes(null)} onClick={() => goes(null)}>
      <i ref={lit} className="lit-row" aria-hidden="true" />
      {children}
    </div>
  );
}

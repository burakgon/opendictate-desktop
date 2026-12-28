// A page: a bar with what can be done with it, which stays above while the page goes on below it, and at its top what it is
// about (Top.tsx). The page of a meeting has a bar of its own, see
// pages/Meeting.tsx.

import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Docked, scrolls } from "../light/Light";
import type { Place } from "../lib/how";
import { calm } from "../lib/tick";
import { Byline } from "./Byline";
import { cx } from "./ui";

/** How far each page was scrolled when the user left it. */
const places = new Map<string, number>();
/** From here on its top is gone, where a page doesn't say anything else. */
const GONE = 104;

/** `name`: the page comes back as it was left. `by`: whose work is done here. They stand at the end of the bar, on every page in the
 *  same place. `tools`: what stands before them, and whether the top is gone. */
export function Page({ name, title, by, star, tools, gone = GONE, className, children }: { gone?: number; name?: string; title: string; by?: Place; star?: boolean; tools?: ReactNode | ((past: boolean) => ReactNode); className?: string; children: ReactNode }) {
  const scroll = useRef<HTMLDivElement>(null);
  const [away, setAway] = useState(false);
  const [past, setPast] = useState(false);
  const goes = (top: number) => {
    if (name) places.set(name, top);
    scrolls(top);
    setAway(top > 4);
    setPast(top > gone);
  };
  useLayoutEffect(() => {
    if (name && scroll.current) scroll.current.scrollTop = places.get(name) ?? 0;
    goes(scroll.current?.scrollTop ?? 0);
  }, [name]);
  const does = typeof tools === "function" ? tools(past) : tools;
  return (
    <div ref={scroll} className={cx("scroll plain", away && "away", past && "past", className)} onScroll={(e) => goes(e.currentTarget.scrollTop)}>
      <header className="bar" data-tauri-drag-region="deep">
        <Docked star={star} up={() => scroll.current?.scrollTo({ top: 0, behavior: calm() ? "auto" : "smooth" })} />
        <h1>{title}</h1>
        {(does || by) && (
          <span className="acts" data-tauri-drag-region="false">
            {does}
            {by && <Byline of={by} />}
          </span>
        )}
      </header>
      {children}
    </div>
  );
}

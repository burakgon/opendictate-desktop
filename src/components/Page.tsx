// A page that scrolls: settings, dictations, and what is there before the first meeting. The page of
// a meeting has a bar and a player of its own, see pages/Meeting.tsx.

import { useLayoutEffect, useRef, type ReactNode } from "react";
import { cx } from "./ui";

/** How far each page was scrolled when the user left it. */
const places = new Map<string, number>();

/** `name`: the page comes back as it was left. */
export function Page({ name, className, children }: { name?: string; className?: string; children: ReactNode }) {
  const scroll = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (name && scroll.current) scroll.current.scrollTop = places.get(name) ?? 0;
  }, [name]);
  return (
    <div ref={scroll} className={cx("scroll plain", className)} onScroll={(e) => name && places.set(name, e.currentTarget.scrollTop)}>
      {/* The window is moved by it. It goes when the page is scrolled. */}
      <i className="grip" data-tauri-drag-region />
      {children}
    </div>
  );
}

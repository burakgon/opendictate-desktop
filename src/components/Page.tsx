import { useImperativeHandle, useLayoutEffect, useRef, type ReactNode, type Ref } from "react";
import { cx } from "./ui";

/** How far each page was scrolled when the user left it. */
const places = new Map<string, number>();

/**
 * A page: the paper that scrolls, and what floats above it on macOS or is docked to its edges
 * elsewhere. `name`: the page comes back as it was left.
 */
export function Page({
  view,
  name,
  top,
  shelf,
  className,
  onScroll,
  children,
  ref,
}: {
  view: string;
  name?: string;
  /** The bar above the page. */
  top: ReactNode;
  /** Everything that has to do with sound, at the foot of it. */
  shelf?: ReactNode;
  className?: string;
  onScroll?: () => void;
  children: ReactNode;
  ref?: Ref<HTMLDivElement>;
}) {
  const main = useRef<HTMLDivElement>(null);
  const scroll = useRef<HTMLDivElement>(null);
  useImperativeHandle(ref, () => scroll.current as HTMLDivElement);
  // Without React: this happens while the user scrolls.
  const moved = () => {
    const y = scroll.current?.scrollTop ?? 0;
    main.current?.toggleAttribute("data-moved", y > 6);
    // The title has gone: it appears in the bar.
    main.current?.toggleAttribute("data-deep", y > 92);
    if (name) places.set(name, y);
    onScroll?.();
  };
  useLayoutEffect(() => {
    if (name && scroll.current) scroll.current.scrollTop = places.get(name) ?? 0;
    moved();
  }, [name]);
  return (
    <div ref={main} className={cx("main", className)} data-view={view}>
      <div ref={scroll} className="scroll" onScroll={moved}>
        {children}
      </div>
      <i className="edge" />
      {shelf && <i className="edge low" />}
      <div className="top" data-tauri-drag-region="deep">
        {top}
      </div>
      {shelf}
    </div>
  );
}

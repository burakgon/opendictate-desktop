import { useLayoutEffect, useRef, useState, type ReactNode, type Ref, useEffect, useImperativeHandle } from "react";
import { isEnter } from "../lib/keys";
import { keys } from "../lib/platform";
import { Close, Search } from "./icons";
import { cx } from "./ui";

/** How far each page was scrolled when the user left it. */
const places = new Map<string, number>();

/** The scrolling part of a page. A line appears above it once something is hidden there. */
export function Sheet({ children, foot, name, ref }: { children: ReactNode; foot?: ReactNode; name?: string; ref?: Ref<HTMLElement> }) {
  const [scrolled, setScrolled] = useState(false);
  const main = useRef<HTMLElement>(null);
  useImperativeHandle(ref, () => main.current as HTMLElement);
  useLayoutEffect(() => {
    if (name && main.current) main.current.scrollTop = places.get(name) ?? 0;
  }, [name]);
  return (
    <>
      <div className={cx("relative h-px shrink-0", scrolled && "bg-rule")} />
      <main
        ref={main}
        className="relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden pb-14 pt-5"
        onScroll={(e) => {
          const top = e.currentTarget.scrollTop;
          setScrolled(top > 2);
          if (name) places.set(name, top);
        }}
      >
        {children}
      </main>
      {foot}
    </>
  );
}

/** Sent when the user wants to find something: the page puts the cursor in its search field. */
export const FIND = "od-find";

export function SearchField({
  value,
  onChange,
  placeholder,
  onEnter,
  autoFocus,
  className,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder: string;
  onEnter?: (back: boolean) => void;
  autoFocus?: boolean;
  className?: string;
}) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const find = () => {
      ref.current?.focus();
      ref.current?.select();
    };
    window.addEventListener(FIND, find);
    return () => window.removeEventListener(FIND, find);
  }, []);
  return (
    <div className={cx("relative", className)}>
      <span className="pointer-events-none absolute left-2 top-1.5 text-ink-3">
        <Search />
      </span>
      <input
        ref={ref}
        type="text"
        autoFocus={autoFocus}
        spellCheck={false}
        autoComplete="off"
        className="control field w-full !pl-[30px] !pr-7"
        value={value}
        placeholder={placeholder}
        title={keys("F")}
        aria-label={placeholder}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            onChange("");
            ref.current?.blur();
          } else if (isEnter(e)) onEnter?.(e.shiftKey);
        }}
      />
      {value && (
        <button type="button" aria-label="Clear" className="absolute right-2 top-2 text-ink-3 hover:text-ink" onClick={() => onChange("")}>
          <Close size={12} />
        </button>
      )}
    </div>
  );
}

/** The text with what was searched for marked in it. */
export function Marked({ text, query }: { text: string; query: string }) {
  const words = query.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return <>{text}</>;
  const pattern = new RegExp(`(${words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})`, "giu");
  return (
    <>
      {text.split(pattern).map((part, i) =>
        i % 2 ? (
          <mark key={i} className="rounded-[2px] bg-amber/25 text-inherit">
            {part}
          </mark>
        ) : (
          part
        ),
      )}
    </>
  );
}

import { useEffect, useRef, type ReactNode } from "react";
import { isEnter } from "../lib/keys";
import { Close, Search } from "./icons";
import { cx, Glass } from "./ui";

/** Sent when the user wants to find something. A page that has a field for it takes the event;
 *  otherwise it is for the one in the sidebar. */
export const FIND = "od-find";
export const askToFind = () => window.dispatchEvent(new Event(FIND, { cancelable: true }));

/** A field to search in. */
export function Find({
  value,
  onChange,
  placeholder,
  inline,
  at,
  autoFocus,
  title,
  onEnter,
  onDown,
  onClose,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder: string;
  /** In the bar above a page, for this page only. */
  inline?: boolean;
  /** Which of how many places is shown. */
  at?: ReactNode;
  autoFocus?: boolean;
  title?: string;
  onEnter?: (back: boolean) => void;
  onDown?: () => void;
  onClose?: () => void;
}) {
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const find = (e: Event) => {
      if (e.defaultPrevented) return;
      if (inline) e.preventDefault();
      field.current?.focus();
      field.current?.select();
    };
    window.addEventListener(FIND, find, inline);
    return () => window.removeEventListener(FIND, find, inline);
  }, [inline]);
  const close = () => {
    onChange("");
    field.current?.blur();
    onClose?.();
  };
  return (
    <label className={cx("find", inline && "inline")}>
      {inline && <Glass />}
      <Search />
      <input
        ref={field}
        type="text"
        autoFocus={autoFocus}
        value={value}
        placeholder={placeholder}
        title={title}
        aria-label={placeholder}
        spellCheck={false}
        autoComplete="off"
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            close();
          } else if (isEnter(e)) onEnter?.(e.shiftKey);
          else if (e.key === "ArrowDown" && onDown) {
            e.preventDefault();
            onDown();
          }
        }}
      />
      {at && <output>{at}</output>}
      {(value || onClose) && (
        <button type="button" className="less" aria-label={onClose ? "Close" : "Clear"} onClick={close}>
          <Close />
        </button>
      )}
    </label>
  );
}

/** The text with what was searched for marked in it. */
export function Marked({ text, query }: { text: string; query: string }) {
  const words = query.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return <>{text}</>;
  const pattern = new RegExp(`(${words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})`, "giu");
  return <>{text.split(pattern).map((part, i) => (i % 2 ? <mark key={i}>{part}</mark> : part))}</>;
}

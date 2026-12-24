import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type Ref,
  type TextareaHTMLAttributes,
} from "react";
import { isEnter, prettyToken, splitAccelerator } from "../lib/keys";
import { Down } from "./icons";

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

// ---------------------------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------------------------

/** One line of the pad: `who` and `when` in the margin, and what in the page. */
export function Entry({
  aside,
  who,
  when,
  onWhen,
  whenTitle,
  className,
  children,
}: {
  aside?: ReactNode;
  who?: ReactNode;
  when?: string;
  onWhen?: () => void;
  whenTitle?: string;
  className?: string;
  children?: ReactNode;
}) {
  return (
    <div className={cx("entry", className)}>
      <div className="aside">
        {aside}
        {(who || when) && (
          <div className="flex items-baseline justify-end gap-2">
            <span className="min-w-0 truncate font-medium">{who}</span>
            {when &&
              (onWhen ? (
                <button className="shrink-0 tabular-nums text-ink-3 hover:text-link" onClick={onWhen} title={whenTitle}>
                  {when}
                </button>
              ) : (
                <span className="shrink-0 tabular-nums text-ink-3" title={whenTitle}>
                  {when}
                </span>
              ))}
          </div>
        )}
      </div>
      <div className="main">{children}</div>
    </div>
  );
}

/** A setting: its name in the margin, its control on the page. */
export function Setting({ name, hint, children, className }: { name?: ReactNode; hint?: ReactNode; children?: ReactNode; className?: string }) {
  return (
    <div className={cx("entry py-2", className)}>
      <div className="aside pt-[4.5px] text-ink-2">{name}</div>
      <div className="main">
        {children && <div className="flex min-h-7 flex-wrap items-center gap-2">{children}</div>}
        {hint && <div className="mt-1 max-w-[62ch] text-small text-ink-2">{hint}</div>}
      </div>
    </div>
  );
}

/** The title of a part of a page. */
export function Heading({ children, className, action }: { children: ReactNode; className?: string; action?: ReactNode }) {
  return (
    <div className={cx("entry", className)}>
      <div />
      <div className="main flex items-baseline justify-between gap-4">
        <h2 className="text-read font-semibold">{children}</h2>
        {action}
      </div>
    </div>
  );
}

/** Something that needs the user, and what to do about it. */
export function Notice({ children, action, className }: { children: ReactNode; action?: ReactNode; className?: string }) {
  return (
    <div role="status" className={cx("flex flex-wrap items-center gap-x-3 gap-y-2", className)}>
      <div className="min-w-[24ch] flex-1 text-amber">{children}</div>
      {action && <div className="flex shrink-0 gap-2">{action}</div>}
    </div>
  );
}

// ---------------------------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------------------------

export function Button({
  primary,
  busy,
  className,
  children,
  ...rest
}: { primary?: boolean; busy?: boolean; ref?: Ref<HTMLButtonElement> } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      {...rest}
      disabled={rest.disabled || busy}
      className={cx(
        "control inline-flex shrink-0 items-center justify-center gap-1.5 whitespace-nowrap px-3",
        primary ? "border-transparent bg-accent text-on-accent active:brightness-90" : "press",
        className,
      )}
    >
      {children}
    </button>
  );
}

/** Text that does something. */
export function Link({ className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button type="button" {...rest} className={cx("link disabled:opacity-45 disabled:hover:no-underline", className)} />;
}

export function IconButton({ label, className, ...rest }: { label: string; ref?: Ref<HTMLButtonElement> } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      {...rest}
      className={cx("inline-flex size-7 shrink-0 items-center justify-center rounded-md text-ink-2 hover:bg-well hover:text-ink disabled:opacity-40", className)}
    />
  );
}

export function Check({
  checked,
  onChange,
  disabled,
  children,
  hint,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
  children: ReactNode;
  hint?: ReactNode;
}) {
  return (
    <div>
      <label className={cx("flex items-start gap-2 py-[4.5px]", disabled && "text-ink-3")}>
        <input type="checkbox" className="mt-[2.5px]" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
        <span>{children}</span>
      </label>
      {hint && <div className="ml-[22px] max-w-[60ch] text-small text-ink-2">{hint}</div>}
    </div>
  );
}

/** A choice between few things, all of them in sight. */
export function Choice<T extends string>({
  value,
  onChange,
  options,
  disabled,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: ReactNode; hint?: ReactNode }[];
  disabled?: boolean;
}) {
  const name = useId();
  return (
    <div role="radiogroup" className="-my-px">
      {options.map((o) => (
        <div key={o.value}>
          <label className="flex items-start gap-2 py-[3.5px]">
            <input type="radio" name={name} className="mt-[2.5px]" checked={o.value === value} disabled={disabled} onChange={() => onChange(o.value)} />
            <span>
              {o.label}
              {o.hint && <span className="text-ink-2">. {o.hint}</span>}
            </span>
          </label>
        </div>
      ))}
    </div>
  );
}

export function Select<T extends string>({
  value,
  onChange,
  options,
  className,
  disabled,
  label,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: string }[];
  className?: string;
  disabled?: boolean;
  label?: string;
}) {
  return (
    <span className={cx("relative inline-flex", className)}>
      <select
        aria-label={label}
        className="control press w-full appearance-none truncate pl-2.5 pr-7"
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value as T)}
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
      <span className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-ink-2">
        <Down size={12} />
      </span>
    </span>
  );
}

export function Text({ className, ...rest }: { ref?: Ref<HTMLInputElement> } & InputHTMLAttributes<HTMLInputElement>) {
  return <input type="text" spellCheck={false} autoComplete="off" {...rest} className={cx("control field w-full", className)} />;
}

/** A key: shown while it is edited, dots otherwise. */
export function Secret({ value, onChange, placeholder, label }: { value: string; onChange: (v: string) => void; placeholder?: string; label?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <Text
      aria-label={label}
      type={open || !value ? "text" : "password"}
      className="font-mono text-small"
      value={value}
      placeholder={placeholder}
      onFocus={() => setOpen(true)}
      onBlur={() => setOpen(false)}
      onChange={(e) => onChange(e.target.value.trim())}
    />
  );
}

/** A text field that grows with what is in it. */
export function Area({ bare, className, value, minRows = 2, ...rest }: { bare?: boolean; minRows?: number } & TextareaHTMLAttributes<HTMLTextAreaElement>) {
  const ref = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const fit = () => {
      el.style.height = "auto";
      el.style.height = `${el.scrollHeight + (bare ? 0 : 2)}px`;
    };
    fit();
    const seen = new ResizeObserver(() => el.offsetWidth !== width && ((width = el.offsetWidth), fit()));
    let width = el.offsetWidth;
    seen.observe(el);
    return () => seen.disconnect();
  }, [value, bare]);
  return <textarea ref={ref} rows={minRows} value={value} {...rest} className={cx("block w-full overflow-hidden", bare ? "bare" : "control field", className)} />;
}

export function Slider({
  value,
  min,
  max,
  step,
  onChange,
  label,
  shown,
}: {
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (v: number) => void;
  label: string;
  shown?: string;
}) {
  return (
    <>
      <input type="range" aria-label={label} className="w-44" value={value} min={min} max={max} step={step} onChange={(e) => onChange(Number(e.target.value))} />
      {shown && <span className="tabular-nums text-ink-2">{shown}</span>}
    </>
  );
}

/** Text that can be changed where it stands. Leaving it saves; Escape takes the change back.
 *  `hint`: what could be filled in where there is nothing, shown to those who point at the line. */
export function Editable({ value, onChange, className, label, hint }: { value: string; onChange: (v: string) => void; className?: string; label: string; hint?: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    if (ref.current && ref.current.textContent !== value && document.activeElement !== ref.current) ref.current.textContent = value;
  }, [value]);
  /** `emptied`: nothing in it means that it is to go. */
  const save = (el: HTMLElement, emptied: boolean) => {
    const text = (el.textContent ?? "").replace(/\s+/g, " ").trim();
    if (text !== value && (text || emptied)) onChange(text);
  };
  // When the page changes under it, it isn't told that it loses the focus.
  const leave = useRef(save);
  leave.current = save;
  useLayoutEffect(() => {
    const el = ref.current;
    return () => {
      if (el && document.activeElement === el) leave.current(el, false);
    };
  }, []);
  return (
    <span
      ref={ref}
      role="textbox"
      aria-label={label}
      data-hint={hint}
      contentEditable="plaintext-only"
      suppressContentEditableWarning
      className={className}
      onMouseDown={(e) => {
        // In an empty one there is nothing a click could put the cursor into: it would end up in
        // the text next to it.
        const el = e.currentTarget;
        if (el.textContent || document.activeElement === el) return;
        e.preventDefault();
        el.focus({ preventScroll: true });
        window.getSelection()?.selectAllChildren(el);
      }}
      onKeyDown={(e) => {
        if (isEnter(e)) {
          e.preventDefault();
          e.currentTarget.blur();
        } else if (e.key === "Escape") {
          e.stopPropagation();
          e.currentTarget.textContent = value;
          e.currentTarget.blur();
        }
      }}
      onBlur={(e) => {
        const el = e.currentTarget;
        // Another app is in front now, but the cursor is still here: the user may be about to
        // fetch what is to stand in it.
        const away = document.activeElement === el;
        // Emptied by hand, a line break may be left in it.
        if (!away && !el.textContent?.trim()) el.textContent = "";
        save(el, !away);
      }}
    />
  );
}

/** The keys of a shortcut. */
export function Keys({ accel, os }: { accel: string; os?: string }) {
  const parts = splitAccelerator(accel);
  if (!parts.length) return <span className="text-ink-3">None</span>;
  return (
    <span className="inline-flex gap-1">
      {parts.map((p) => (
        <kbd key={p} className="key font-sans">
          {prettyToken(p, os)}
        </kbd>
      ))}
    </span>
  );
}

// ---------------------------------------------------------------------------------------------
// Menus and pop-overs
// ---------------------------------------------------------------------------------------------

/** Opens next to the button it belongs to. `children` gets a function that closes it. */
export function Popover({
  button,
  children,
  align = "start",
  className,
  onClose,
}: {
  button: (props: { onClick: () => void; "aria-expanded": boolean; ref: Ref<HTMLButtonElement> }) => ReactNode;
  children: (close: () => void) => ReactNode;
  align?: "start" | "end";
  className?: string;
  onClose?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [place, setPlace] = useState<{ left: number; top: number; maxHeight: number } | null>(null);
  const anchor = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);

  const close = useCallback(() => {
    setOpen(false);
    setPlace(null);
    onClose?.();
  }, [onClose]);

  useLayoutEffect(() => {
    if (!open) return;
    const settle = () => {
      const a = anchor.current?.getBoundingClientRect();
      const p = panel.current;
      if (!a || !p) return;
      const gap = 5;
      const edge = 10;
      const [w, h] = [p.offsetWidth, p.scrollHeight + 2];
      const left = Math.max(edge, Math.min(align === "end" ? a.right - w : a.left, window.innerWidth - w - edge));
      const below = window.innerHeight - a.bottom - gap - edge;
      const above = a.top - gap - edge;
      const down = h <= below || below >= above;
      const maxHeight = down ? below : above;
      setPlace({ left, top: down ? a.bottom + gap : a.top - gap - Math.min(h, maxHeight), maxHeight });
    };
    settle();
    const seen = new ResizeObserver(settle);
    if (panel.current) seen.observe(panel.current);
    window.addEventListener("resize", settle);
    return () => {
      seen.disconnect();
      window.removeEventListener("resize", settle);
    };
  }, [open, align]);

  useEffect(() => {
    if (!open) return;
    const outside = (e: Event) => {
      const t = e.target as Node;
      if (!panel.current?.contains(t) && !anchor.current?.contains(t)) close();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        close();
        anchor.current?.focus({ preventScroll: true });
      }
    };
    window.addEventListener("mousedown", outside, true);
    window.addEventListener("scroll", outside, true);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("mousedown", outside, true);
      window.removeEventListener("scroll", outside, true);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", key, true);
    };
  }, [open, close]);

  return (
    <>
      {button({ onClick: () => (open ? close() : setOpen(true)), "aria-expanded": open, ref: anchor })}
      {open && (
        <div
          ref={panel}
          className={cx("fixed z-50 overflow-y-auto rounded-lg bg-raised text-left font-normal text-ink shadow-pop", className)}
          // Not `visibility`: a field in it couldn't take the focus.
          style={place ?? { left: 0, top: 0, opacity: 0 }}
        >
          {children(close)}
        </div>
      )}
    </>
  );
}

export function MenuItem({ onClick, children, keys, disabled }: { onClick: () => void; children: ReactNode; keys?: string; disabled?: boolean }) {
  return (
    <button
      type="button"
      role="menuitem"
      disabled={disabled}
      onClick={onClick}
      className="flex min-h-7 w-full items-center justify-between gap-6 rounded-md px-2.5 py-1 text-left hover:bg-well focus-visible:outline-offset-[-2px] disabled:text-ink-3 disabled:hover:bg-transparent"
    >
      <span>{children}</span>
      {keys && <span className="text-ink-3">{keys}</span>}
    </button>
  );
}

export const MenuLine = () => <div className="mx-2.5 my-1 h-px bg-rule" />;

/** A question in the middle of the window. A field with `data-start` gets the cursor. */
export function Dialog({ title, children, actions, onClose }: { title: string; children: ReactNode; actions: ReactNode; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
    ref.current?.querySelector<HTMLElement>("[data-start]")?.focus();
  }, []);
  return (
    <dialog
      ref={ref}
      aria-label={title}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onMouseDown={(e) => e.target === ref.current && onClose()}
      className="m-auto w-[440px] max-w-[calc(100vw-48px)] rounded-lg bg-raised p-0 text-ink shadow-pop backdrop:bg-shade"
    >
      <div className="px-6 pb-5 pt-5">
        <h2 className="text-read font-semibold">{title}</h2>
        <div className="mt-2">{children}</div>
        <div className="mt-5 flex justify-end gap-2">{actions}</div>
      </div>
    </dialog>
  );
}

// ---------------------------------------------------------------------------------------------
// Short messages
// ---------------------------------------------------------------------------------------------

type Say = (text: string, problem?: boolean) => void;
const SayContext = createContext<Say>(() => {});

export function Messages({ children }: { children: ReactNode }) {
  const [message, setMessage] = useState<{ text: string; problem: boolean } | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const say = useCallback<Say>((text, problem = false) => {
    setMessage({ text, problem });
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setMessage(null), problem ? 7000 : 2200);
  }, []);
  return (
    <SayContext.Provider value={say}>
      {children}
      <div aria-live="polite" className="pointer-events-none fixed inset-x-0 bottom-16 z-[60] flex justify-center px-10">
        {message && (
          <div className="max-w-[560px] rounded-lg bg-ink px-3.5 py-2 text-paper shadow-pop">
            {message.text}
          </div>
        )}
      </div>
    </SayContext.Provider>
  );
}

/** Says something at the bottom of the window for a moment. */
export function useSay(): Say {
  return useContext(SayContext);
}

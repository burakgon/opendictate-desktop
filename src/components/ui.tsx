import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type CSSProperties,
  type InputHTMLAttributes,
  type KeyboardEvent as Pressed,
  type PointerEvent as Pointed,
  type ReactNode,
  type Ref,
  type TextareaHTMLAttributes,
} from "react";
import { createPortal } from "react-dom";
import { isEnter, prettyToken, splitAccelerator } from "../lib/keys";
import { useLeaving } from "../lib/leaving";
import { isMac } from "../lib/platform";
import { colour, SHAPES } from "../lib/voices";
import { Down, Tick } from "./icons";

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

/** What controls are made of: glass on macOS, nothing at all elsewhere. See styles/window.css. */
export const Glass = ({ kind }: { kind?: "clear" | "tint" }) => <i className={cx("glass", kind)} />;

/** The sign of a voice, in its colour. */
export function Mark({ who }: { who: number | undefined }) {
  const shape = SHAPES[who ?? -1] ?? [8, 11, 8];
  return (
    <svg className="mark" viewBox="0 0 14 14" width="14" height="14" aria-hidden="true" style={{ color: colour(who) }}>
      {shape.map((h, i) => (
        <rect key={i} x={i * 5} y={(14 - h) / 2} width="3.4" height={h} rx="1.7" fill="currentColor" />
      ))}
    </svg>
  );
}

/** Something that needs the user, and what to do about it. */
export function Notice({ title, children, action, className }: { title?: ReactNode; children?: ReactNode; action?: ReactNode; className?: string }) {
  return (
    <div role="status" className={cx("notice", className)}>
      <div>
        {title && <b>{title}</b>}
        {children && <p>{children}</p>}
      </div>
      {action && <div className="control">{action}</div>}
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
    <button type="button" {...rest} disabled={rest.disabled || busy} className={cx("soft", primary && "strong", className)}>
      {children}
    </button>
  );
}

/** Text that does something. */
export function Link({ className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button type="button" {...rest} className={cx("link", className)} />;
}

export function IconButton({ label, className, ...rest }: { label: string; ref?: Ref<HTMLButtonElement> } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button type="button" aria-label={label} title={label} {...rest} className={className} />;
}

export function Toggle({ checked, onChange, label, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button type="button" role="switch" className="switch" aria-checked={checked} aria-label={label} disabled={disabled} onClick={() => onChange(!checked)}>
      <i />
    </button>
  );
}

/** A choice between few things, all of them in sight. Its thumb can be dragged. */
export function Seg<T extends string>({
  value,
  onChange,
  options,
  label,
  glass,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: string }[];
  label: string;
  /** It floats above the page. */
  glass?: boolean;
}) {
  const box = useRef<HTMLDivElement>(null);
  const thumb = useRef<HTMLElement>(null);
  const drop = useRef<HTMLElement>(null);
  const [held, setHeld] = useState(false);
  const parts = () => [...(box.current?.querySelectorAll<HTMLElement>("[data-v]") ?? [])];

  const settle = useCallback(() => {
    const on = box.current?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (!on?.offsetWidth) return;
    for (const t of [thumb.current, drop.current]) {
      if (!t) continue;
      t.style.width = `${on.offsetWidth}px`;
      t.style.translate = `${on.offsetLeft}px 0`;
    }
    // Where it is at first, it doesn't slide to.
    if (!box.current?.dataset.ready) requestAnimationFrame(() => box.current && (box.current.dataset.ready = "1"));
  }, []);
  useLayoutEffect(settle, [value, options, settle]);
  useEffect(() => {
    const seen = new ResizeObserver(settle);
    if (box.current) seen.observe(box.current);
    return () => seen.disconnect();
  }, [settle]);

  const hold = (e: Pointed) => {
    if (e.button || !box.current) return;
    const all = parts();
    // Without glass it is the thumb itself that is moved.
    const moving = isMac ? drop.current : thumb.current;
    const left = box.current.getBoundingClientRect().left;
    const middle = (b: HTMLElement) => b.offsetLeft + b.offsetWidth / 2;
    const near = (x: number) => all.reduce((a, b) => (Math.abs(middle(b) - x) < Math.abs(middle(a) - x) ? b : a));
    const last = all[all.length - 1];
    const go = (x: number) => {
      const w = near(x).offsetWidth;
      if (!moving) return;
      moving.style.width = `${w}px`;
      moving.style.translate = `${Math.max(all[0].offsetLeft, Math.min(last.offsetLeft + last.offsetWidth - w, x - w / 2))}px 0`;
    };
    const move = (ev: PointerEvent) => go(ev.clientX - left);
    const end = (ev: PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      setHeld(false);
      const chosen = near(ev.clientX - left).dataset.v as T;
      if (ev.type === "pointerup" && chosen !== value) onChange(chosen);
      else settle();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    setHeld(true);
    go(e.clientX - left);
  };
  const key = (e: Pressed) => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const at = options.findIndex((o) => o.value === value);
    const next = (at + step + options.length) % options.length;
    onChange(options[next].value);
    parts()[next]?.focus();
  };
  return (
    <div
      ref={box}
      role="tablist"
      aria-label={label}
      className={cx("seg", held && "held")}
      // Its rim, in a bar that the window is moved by, is still a part of it.
      data-tauri-drag-region="false"
      onPointerDown={hold}
      onKeyDown={key}
    >
      {glass && <Glass />}
      <i ref={thumb} className="thumb" />
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="tab"
          data-v={o.value}
          aria-selected={o.value === value}
          tabIndex={o.value === value ? 0 : -1}
          // A click without a pointer: from the keyboard, or from what reads the screen aloud.
          onClick={(e) => e.detail === 0 && onChange(o.value)}
        >
          {o.label}
        </button>
      ))}
      <i ref={drop} className="drop">
        <Glass kind="clear" />
      </i>
    </div>
  );
}

export interface Option<T extends string> {
  value: T;
  label: string;
  /** A line below the name. */
  note?: string;
  icon?: ReactNode;
}
/** A string is a heading above the options that follow it, an empty one a line. */
export type Options<T extends string> = (Option<T> | string)[];

/** A choice between many things: a button that says what is chosen, and a menu. */
export function Pick<T extends string>({
  value,
  onChange,
  options,
  label,
  shown,
  icon,
  disabled,
}: {
  value: T;
  onChange: (v: T) => void;
  options: Options<T>;
  label: string;
  /** What stands on the button, where it is more than the name. */
  shown?: ReactNode;
  icon?: ReactNode;
  disabled?: boolean;
}) {
  const name = options.find((o): o is Option<T> => typeof o !== "string" && o.value === value)?.label;
  return (
    <Popover
      align="end"
      button={(props) => (
        <button type="button" className="pick" aria-haspopup="menu" aria-label={`${label}: ${name ?? value}`} disabled={disabled} {...props}>
          {icon}
          <span>{shown ?? name ?? value}</span>
          <Down />
        </button>
      )}
    >
      {(close) => <Choices value={value} options={options} onChange={(v) => (close(), onChange(v))} />}
    </Popover>
  );
}

/** What can be chosen, one below the other. */
export function Choices<T extends string>({ value, options, onChange }: { value: T | null; options: Options<T>; onChange: (v: T) => void }) {
  return options.map((o, i) =>
    typeof o === "string" ? (
      o ? <h4 key={i}>{o}</h4> : <hr key={i} />
    ) : (
      <button key={i} type="button" role="menuitemradio" aria-checked={o.value === value} onClick={() => onChange(o.value)}>
        {o.icon}
        <span>
          {o.label}
          {o.note && <small>{o.note}</small>}
        </span>
        {o.value === value && <Tick />}
      </button>
    ),
  );
}

export function Text({ className, ...rest }: { ref?: Ref<HTMLInputElement> } & InputHTMLAttributes<HTMLInputElement>) {
  return <input type="text" spellCheck={false} autoComplete="off" {...rest} className={cx("field", className)} />;
}

/** A key: shown while it is edited, dots otherwise. */
export function Secret({ value, onChange, placeholder, label, autoFocus }: { value: string; onChange: (v: string) => void; placeholder?: string; label?: string; autoFocus?: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <Text
      aria-label={label}
      type={open || !value ? "text" : "password"}
      value={value}
      placeholder={placeholder}
      autoFocus={autoFocus}
      onFocus={() => setOpen(true)}
      onBlur={() => setOpen(false)}
      onChange={(e) => onChange(e.target.value.trim())}
    />
  );
}

/** A text field that grows with what is in it. */
export function Area({ className, value, minRows = 2, ...rest }: { minRows?: number; ref?: Ref<HTMLTextAreaElement> } & TextareaHTMLAttributes<HTMLTextAreaElement>) {
  const own = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const el = own.current;
    if (!el) return;
    const fit = () => {
      el.style.height = "auto";
      el.style.height = `${el.scrollHeight}px`;
    };
    fit();
    let width = el.offsetWidth;
    const seen = new ResizeObserver(() => el.offsetWidth !== width && ((width = el.offsetWidth), fit()));
    seen.observe(el);
    return () => seen.disconnect();
  }, [value]);
  return <textarea ref={own} rows={minRows} spellCheck={false} value={value} {...rest} className={cx("field area", className)} />;
}

export function Slide({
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
  shown: string;
}) {
  const done = `${((value - min) / (max - min)) * 100}%`;
  return (
    <span className="slide">
      <input type="range" aria-label={label} aria-valuetext={shown} value={value} min={min} max={max} step={step} style={{ "--p": done } as CSSProperties} onChange={(e) => onChange(Number(e.target.value))} />
      <output>{shown}</output>
    </span>
  );
}

/** Text that can be changed where it stands. Leaving it saves; Escape takes the change back.
 *  `hint`: what could be filled in where there is nothing, shown to those who point at the line. */
export function Editable({ value, onChange, className, label, hint }: { value: string; onChange: (v: string) => void; className?: string; label: string; hint?: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  // What stood here before the user typed something. Only that is saved: the text may change while
  // the cursor is in it.
  const before = useRef<string | null>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el && el.textContent !== value && !(before.current !== null && document.activeElement === el)) el.textContent = value;
  }, [value]);
  /** `over`: the cursor doesn't come back. Nothing in it means then that it is to go. */
  const save = (el: HTMLElement, over: boolean) => {
    const text = (el.textContent ?? "").replace(/\s+/g, " ").trim();
    if (before.current === null || (!text && !over)) return;
    if (over) before.current = null;
    if (text !== value) onChange(text);
  };
  useLeaving((over) => ref.current && save(ref.current, over));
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
      onInput={() => void (before.current ??= value)}
      onKeyDown={(e) => {
        if (isEnter(e)) {
          e.preventDefault();
          e.currentTarget.blur();
        } else if (e.key === "Escape") {
          e.stopPropagation();
          const back = before.current ?? value;
          before.current = null;
          e.currentTarget.textContent = back;
          // It has been saved while another window was in front.
          if (back !== value) onChange(back);
          e.currentTarget.blur();
        }
      }}
      onBlur={(e) => {
        const el = e.currentTarget;
        // Another window is in front now, but the cursor is still here: the user may be about to
        // fetch what is to stand in it.
        if (document.activeElement === el) return;
        // Emptied by hand, a line break may be left in it.
        if (!el.textContent?.trim()) el.textContent = "";
        save(el, true);
      }}
    />
  );
}

/** The keys of a shortcut. */
export function Keys({ accel, os }: { accel: string; os?: string }) {
  return (
    <span className="caps">
      {splitAccelerator(accel).map((p) => (
        <Cap key={p} name={prettyToken(p, os)} />
      ))}
    </span>
  );
}

/** One key. Which of two it is stands small beside its sign. */
export function Cap({ name }: { name: string }) {
  const [, side, key] = /^(right|left) (.+)$/i.exec(name) ?? [];
  return (
    <kbd className="cap">
      {side && <small>{side.toLowerCase()}</small>}
      {key ?? name}
    </kbd>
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
  most = 340,
  className,
  onClose,
}: {
  button: (props: { onClick: () => void; "aria-expanded": boolean; ref: Ref<HTMLButtonElement> }) => ReactNode;
  children: (close: () => void) => ReactNode;
  align?: "start" | "end";
  /** How tall it may get before it scrolls. */
  most?: number;
  className?: string;
  onClose?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [place, setPlace] = useState<{ left: number; top: number; room: number; up: boolean } | null>(null);
  const anchor = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const roll = useRef<HTMLDivElement>(null);
  const left = useRef(onClose);
  left.current = onClose;

  const close = useCallback(() => {
    setOpen(false);
    setPlace(null);
    if (panel.current?.contains(document.activeElement)) anchor.current?.focus({ preventScroll: true });
    left.current?.();
  }, []);

  useLayoutEffect(() => {
    if (!open) return;
    const settle = () => {
      const a = anchor.current?.getBoundingClientRect();
      const p = panel.current;
      const inside = roll.current;
      if (!a || !p || !inside) return;
      const gap = 6;
      const edge = 10;
      const frame = p.offsetHeight - inside.offsetHeight;
      const tall = Math.min((inside.firstElementChild as HTMLElement).offsetHeight, most);
      const below = window.innerHeight - a.bottom - gap - edge - frame;
      const above = a.top - gap - edge - frame;
      const up = tall > below && above > below;
      const room = Math.min(tall, up ? above : below);
      const x = Math.max(edge, Math.min(align === "end" ? a.right - p.offsetWidth : a.left, window.innerWidth - p.offsetWidth - edge));
      setPlace({ left: x, top: up ? a.top - gap - room - frame : a.bottom + gap, room, up });
    };
    settle();
    const seen = new ResizeObserver(settle);
    for (const el of roll.current?.children ?? []) seen.observe(el);
    window.addEventListener("resize", settle);
    return () => {
      seen.disconnect();
      window.removeEventListener("resize", settle);
    };
  }, [open, align, most]);

  // What is chosen is in sight, and has the focus, unless something in there took it already.
  const placed = !!place;
  useEffect(() => {
    const box = roll.current;
    if (!placed || !box || box.contains(document.activeElement)) return;
    const on = box.querySelector<HTMLElement>('[aria-checked="true"]') ?? box.querySelector<HTMLElement>("button");
    if (!on) return;
    box.scrollTop = on.offsetTop - 90;
    on.focus({ preventScroll: true });
  }, [placed]);

  useEffect(() => {
    if (!open) return;
    const at = anchor.current?.getBoundingClientRect().top ?? 0;
    const outside = (e: Event) => {
      const t = e.target as Node;
      if (!panel.current?.contains(t) && !anchor.current?.contains(t)) close();
    };
    // It goes when its button is scrolled away, not when the page only comes to rest.
    const scrolled = () => Math.abs((anchor.current?.getBoundingClientRect().top ?? 0) - at) > 4 && close();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        // The dialog it is in stays.
        e.preventDefault();
        e.stopPropagation();
        return close();
      }
      const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
      const all = [...(roll.current?.querySelectorAll<HTMLElement>("button:not(:disabled)") ?? [])];
      if (!step || !all.length || (e.target as HTMLElement).closest("input, textarea")) return;
      e.preventDefault();
      const now = all.indexOf(document.activeElement as HTMLElement);
      all[now < 0 ? 0 : (now + step + all.length) % all.length].focus();
    };
    window.addEventListener("mousedown", outside, true);
    window.addEventListener("scroll", scrolled, true);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("mousedown", outside, true);
      window.removeEventListener("scroll", scrolled, true);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", key, true);
    };
  }, [open, close]);

  return (
    <>
      {button({ onClick: () => (open ? close() : setOpen(true)), "aria-expanded": open, ref: anchor })}
      {open &&
        createPortal(
          <div
            ref={panel}
            role="menu"
            className={cx("menu pop", align === "start" && "from-left", place?.up && "up", place && "on", className)}
            // Not `visibility`: a field in it couldn't take the focus.
            style={place ? { left: place.left, top: place.top } : { left: 0, top: 0 }}
          >
            <Glass />
            <div ref={roll} className="roll" style={place ? { height: place.room } : undefined}>
              <div>{children(close)}</div>
            </div>
          </div>,
          // Nothing outside a dialog can be reached while it is open.
          anchor.current?.closest("dialog") ?? document.querySelector(".win") ?? document.body,
        )}
    </>
  );
}

export function MenuItem({ onClick, children, note, keys, disabled }: { onClick: () => void; children: ReactNode; note?: string; keys?: string; disabled?: boolean }) {
  return (
    <button type="button" role="menuitem" disabled={disabled} onClick={onClick}>
      <span>
        {children}
        {note && <small>{note}</small>}
      </span>
      {keys && <kbd>{keys}</kbd>}
    </button>
  );
}

export const MenuLine = () => <hr />;

/** A question in the middle of the window. A field with `data-start` gets the cursor. */
export function Dialog({ title, children, actions, onClose, wide }: { title: string; children: ReactNode; actions: ReactNode; onClose: () => void; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const before = document.activeElement;
    ref.current?.showModal();
    ref.current?.querySelector<HTMLElement>("[data-start]")?.focus();
    return () => {
      if (before instanceof HTMLElement) before.focus({ preventScroll: true });
    };
  }, []);
  return createPortal(
    <dialog
      ref={ref}
      aria-label={title}
      className={cx("dialog", wide && "wide")}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onMouseDown={(e) => e.target === ref.current && onClose()}
    >
      <div>
        <h2>{title}</h2>
        {children}
        <div className="actions">{actions}</div>
      </div>
    </dialog>,
    document.querySelector(".win") ?? document.body,
  );
}

// ---------------------------------------------------------------------------------------------
// Short messages
// ---------------------------------------------------------------------------------------------

type Say = (text: string, problem?: boolean) => void;
const SayContext = createContext<Say>(() => {});

export function Messages({ children }: { children: ReactNode }) {
  const [text, setText] = useState("");
  const [on, setOn] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  const say = useCallback<Say>((text, problem = false) => {
    setText(text);
    setOn(true);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setOn(false), problem ? 7000 : 1800);
  }, []);
  return (
    <SayContext.Provider value={say}>
      {children}
      <div role="status" className={cx("toast", on && "on")}>
        <Glass />
        <span>{text}</span>
      </div>
    </SayContext.Provider>
  );
}

/** Says something above the page for a moment. */
export function useSay(): Say {
  return useContext(SayContext);
}

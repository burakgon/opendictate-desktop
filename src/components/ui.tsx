// What every page is made of: buttons, fields, menus, questions.

import { AnimatePresence, motion } from "motion/react";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type Ref,
  type TextareaHTMLAttributes,
} from "react";
import { createPortal } from "react-dom";
import { capsOf, isEnter } from "../lib/keys";
import { useLeaving } from "../lib/leaving";
import { pops } from "../lib/move";
import { said, say } from "../lib/say";

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

/** Something that needs the user, and what to do about it. `plain`: nothing is wrong. `sign`: a picture of it. */
export function Notice({ title, children, action, plain, sign }: { title?: ReactNode; children?: ReactNode; action?: ReactNode; plain?: boolean; sign?: ReactNode }) {
  return (
    <div role="status" className={cx("notice", plain && "plain", !!sign && "shown")}>
      {sign}
      <div>
        {title && <b>{title}</b>}
        {children && <p>{children}</p>}
      </div>
      {action && <span className="does">{action}</span>}
    </div>
  );
}

// Buttons -------------------------------------------------------------------------------------

type ButtonProps = { ref?: Ref<HTMLButtonElement> } & ButtonHTMLAttributes<HTMLButtonElement>;

/** `primary`: what most people want. `quiet`: what few people want. */
export function Button({ primary, quiet, bad, busy, className, children, ...rest }: { primary?: boolean; quiet?: boolean; bad?: boolean; busy?: boolean } & ButtonProps) {
  return (
    <button type="button" {...rest} disabled={rest.disabled || busy} className={cx(quiet ? "text-button" : "press", primary && "strong", bad && "bad", className)}>
      {children}
    </button>
  );
}

/** Text that does something. */
export function Link({ className, ...rest }: ButtonProps) {
  return <button type="button" {...rest} className={cx("link", className)} />;
}

export function IconButton({ label, className, ...rest }: { label: string } & ButtonProps) {
  return <button type="button" aria-label={label} {...rest} className={cx("icon", className)} />;
}

/** Only the switch. In the settings the whole row is one, see `Toggle` in controls.tsx. */
export function Switch({ checked, onChange, label }: { checked: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <button type="button" role="switch" className="turns-it" aria-checked={checked} aria-label={label} onClick={() => onChange(!checked)}>
      <span className={cx("switch", checked && "on")}>
        <i />
      </span>
    </button>
  );
}

// Fields --------------------------------------------------------------------------------------

export function Text({ className, ...rest }: { ref?: Ref<HTMLInputElement> } & InputHTMLAttributes<HTMLInputElement>) {
  return <input type="text" spellCheck={false} autoComplete="off" {...rest} className={cx("put", className)} />;
}

/** A key: shown while it is edited, dots otherwise. */
export function Secret({ value, onChange, className, ...rest }: { value: string; onChange: (v: string) => void } & Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange">) {
  const [open, setOpen] = useState(false);
  return (
    <Text
      {...rest}
      className={cx("wide", className)}
      type={open || !value ? "text" : "password"}
      value={value}
      onFocus={() => setOpen(true)}
      onBlur={() => setOpen(false)}
      onChange={(e) => onChange(e.target.value.trim())}
    />
  );
}

/** Makes a text field as tall as what is in it, now and when it gets another width. */
export function useGrows(value: string, ref?: Ref<HTMLTextAreaElement>) {
  const own = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const el = own.current;
    if (!el) return;
    if (typeof ref === "function") ref(el);
    else if (ref) ref.current = el;
    const fit = () => {
      el.style.height = "auto";
      el.style.height = `${el.scrollHeight}px`;
    };
    fit();
    let width = el.offsetWidth;
    const seen = new ResizeObserver(() => {
      if (el.offsetWidth === width) return;
      width = el.offsetWidth;
      fit();
    });
    seen.observe(el);
    return () => seen.disconnect();
  }, [value]);
  return own;
}
export function Area({ className, value, minRows = 2, ref, ...rest }: { value: string; minRows?: number; ref?: Ref<HTMLTextAreaElement> } & Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "value">) {
  return <textarea ref={useGrows(value, ref)} rows={minRows} spellCheck={false} value={value} {...rest} className={cx("put area", className)} />;
}

/** The first sentence of a statement, and the rest of it. */
export function firstOf(text: string): [string, string] {
  // A title before a name, or "e.g.", isn't the end of a sentence.
  const end = /^.{14,}?[^\s.]{3,}[.?!…](?= )/u.exec(text)?.[0].length ?? 0;
  return end ? [text.slice(0, end), text.slice(end + 1)] : [text, ""];
}

/** Text that can be changed where it stands. Leaving it saves; Escape takes the change back.
 *  `hint`: what could be filled in where there is nothing, shown to those who point at the line. */
export function Editable({ value, onChange, className, label, hint, eased, ref: outer }: { value: string; onChange: (v: string) => void; className?: string; label: string; hint?: string; /** Its first sentence stands out. */ eased?: boolean; ref?: Ref<HTMLSpanElement> }) {
  const ref = useRef<HTMLSpanElement>(null);
  const fill = (el: HTMLElement, text: string) => {
    const [head, rest] = eased ? firstOf(text) : [text, ""];
    el.textContent = head;
    if (!rest) return;
    const quiet = document.createElement("i");
    quiet.textContent = rest;
    el.append(" ", quiet);
  };
  // What stood here before the user typed something. Only that is saved: the text may change while
  // the cursor is in it.
  const before = useRef<string | null>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el && el.textContent !== value && !(before.current !== null && document.activeElement === el)) fill(el, value);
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
    if (typeof outer === "function") outer(el);
    else if (outer) outer.current = el;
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
      className={cx("editable", className)}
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
          fill(e.currentTarget, back);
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
      {capsOf(accel, os).map((c) => (
        <kbd key={c.side + c.sign}>{`${c.side} ${c.sign}`.trim()}</kbd>
      ))}
    </span>
  );
}

// Menus --------------------------------------------------------------------------------------------

export interface Opener {
  onClick: () => void;
  "aria-expanded": boolean;
  ref: Ref<HTMLButtonElement>;
}

/** Opens next to the button it belongs to. `children` gets a function that closes it. */
export function Popover({
  button,
  children,
  foot,
  align = "start",
  most = 340,
  className,
  onClose,
}: {
  button: (props: Opener) => ReactNode;
  children: (close: () => void) => ReactNode;
  /** What stays in sight below it. */
  foot?: ReactNode;
  align?: "start" | "end";
  /** How tall it may get before it scrolls. */
  most?: number;
  className?: string;
  onClose?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [place, setPlace] = useState<{ left: number; top: number; room: number; up: boolean; from: string } | null>(null);
  const anchor = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const roll = useRef<HTMLDivElement>(null);
  const left = useRef(onClose);
  left.current = onClose;

  const close = useCallback(() => {
    setOpen(false);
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
      const [gap, edge] = [6, 10];
      const frame = p.offsetHeight - inside.offsetHeight;
      const tall = Math.min((inside.firstElementChild as HTMLElement).offsetHeight, most);
      const below = window.innerHeight - a.bottom - gap - edge - frame;
      const above = a.top - gap - edge - frame;
      const up = tall > below && above > below;
      const room = Math.min(tall, up ? above : below);
      const x = Math.max(edge, Math.min(align === "end" ? a.right - p.offsetWidth : a.left, window.innerWidth - p.offsetWidth - edge));
      // It comes out of the middle of its button.
      const mid = Math.max(18, Math.min(p.offsetWidth - 18, a.left + a.width / 2 - x));
      // On whole points, so that letters and signs stand on the same line.
      setPlace({ left: Math.round(x), top: Math.round(up ? a.top - gap - room - frame : a.bottom + gap), room, up, from: `${mid}px ${up ? `calc(100% + ${gap + a.height / 2}px)` : `${-gap - a.height / 2}px`}` });
    };
    settle();
    const seen = new ResizeObserver(settle);
    for (const el of roll.current?.children ?? []) seen.observe(el);
    window.addEventListener("resize", settle);
    return () => {
      seen.disconnect();
      window.removeEventListener("resize", settle);
      setPlace(null);
    };
  }, [open, align, most]);

  // What is chosen is in sight, and has the focus, unless something in there took it already.
  const placed = !!place;
  useEffect(() => {
    const box = roll.current;
    if (!placed || !box) return;
    const on = box.querySelector<HTMLElement>('[aria-checked="true"]') ?? box.querySelector<HTMLElement>("button");
    if (!on) return;
    box.scrollTop += on.getBoundingClientRect().top - box.getBoundingClientRect().top - box.clientHeight * 0.4;
    if (!box.contains(document.activeElement)) on.focus({ preventScroll: true });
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
      if (!step || !all.length || (e.target as HTMLElement).closest("textarea")) return;
      e.preventDefault();
      const now = all.indexOf(document.activeElement as HTMLElement);
      all[now < 0 ? (step > 0 ? 0 : all.length - 1) : (now + step + all.length) % all.length].focus();
    };
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("scroll", scrolled, true);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("scroll", scrolled, true);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", key, true);
    };
  }, [open, close]);

  return (
    <>
      {button({ onClick: () => (open ? close() : setOpen(true)), "aria-expanded": open, ref: anchor })}
      {createPortal(
        <AnimatePresence>
          {open && (
            <motion.div
              ref={panel}
              role="menu"
              className={cx("sheet pops", className)}
              data-lens="panel"
              // Not `visibility`: a field in it couldn't take the focus.
              style={place ? { left: place.left, top: place.top, transformOrigin: place.from } : { left: 0, top: 0 }}
              initial={{ opacity: 0, scale: 0.35 }}
              animate={place ? { opacity: 1, scale: 1 } : { opacity: 0, scale: 0.35 }}
              exit={{ opacity: 0, scale: 0.8, transition: { duration: 0.12, ease: "easeIn" } }}
              transition={{ ...pops, opacity: { duration: 0.1 } }}
            >
              <div ref={roll} className="roll" style={place ? { height: place.room } : undefined}>
                <div>{children(close)}</div>
              </div>
              {foot}
            </motion.div>
          )}
        </AnimatePresence>,
        // Nothing outside a dialog can be reached while it is open.
        anchor.current?.closest("dialog") ?? document.querySelector(".desk") ?? document.body,
      )}
    </>
  );
}

export function MenuItem({ icon, onClick, children, note, keys, disabled, bad }: { icon?: ReactNode; onClick: () => void; children: ReactNode; note?: string; keys?: string; disabled?: boolean; bad?: boolean }) {
  return (
    <button type="button" role="menuitem" className={cx(bad && "bad", !!note && "noted")} disabled={disabled} onClick={onClick}>
      {icon}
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
export function Dialog({ title, children, actions, onClose }: { title: string; children: ReactNode; actions: ReactNode; onClose: () => void }) {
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
      className="dialog"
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
    document.querySelector(".desk") ?? document.body,
  );
}

// Short messages ------------------------------------------------------------------------------------

/** Where `say` is seen. */
export function Toast() {
  const now = said.use();
  return (
    <AnimatePresence>
      {now && (
        <motion.div key={now.text} className={cx("toast", now.act && "can-act")} role="status" data-lens="" initial={{ opacity: 0, y: 18, scale: 0.7 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: 8, scale: 0.9, transition: { duration: 0.14 } }} transition={pops}>
          {now.text}
          {now.act && (
            <button type="button" className="acts-now" onClick={() => (said.set(null), now.act!.does())}>
              {now.act.name}
            </button>
          )}
        </motion.div>
      )}
    </AnimatePresence>
  );
}

/** Says something at the foot of the page for a moment. */
export const useSay = () => say;

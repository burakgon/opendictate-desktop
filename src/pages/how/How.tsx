// The panel in which one sees how something is done, and by whom: step by step, from the voice to the text. It comes out of the
// line below the moon, or out of a button that leads here. What can be chosen about a step is one click further, in the same
// place. The settings only have what is the same for everything.

import { AnimatePresence, motion, useIsPresent } from "motion/react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Segments } from "../../components/controls";
import { Back, Right } from "../../components/icons";
import { Logo } from "../../components/logos";
import { called, LEVELS, useChoose } from "../../components/ModelPicker";
import { Swap } from "../../components/parts";
import { cx, Link, Switch } from "../../components/ui";
import type { Account } from "../../lib/api";
import { setLevel, type Job } from "../../lib/catalog";
import { closeHow, how, type Asked } from "../../lib/how";
import { useNav } from "../../lib/nav";
import { serviceOf } from "../../lib/services";
import { calm } from "../../lib/tick";
import { Unfolds } from "../../lib/unfolds";
import { Line, of, shown, useWorld, type World } from "../settings/parts";
import { useDevices } from "./Dictate";
import { goes, Sign, thinksHow, useDoer, type Step, type Way } from "./parts";
import { WAYS } from "./ways";
import { Connects, Who } from "./Who";

/** So wide it is, in px. */
const WIDE = 384;
/** How far down the picture of a step begins, and how large it is. */
const PLACE = { model: { top: 9, size: 34 }, plain: { top: 7, size: 26 } };
const placeOf = (s: Step) => (s.job ? PLACE.model : PLACE.plain);

export function How() {
  const asked = how.use();
  // It is still there while it goes back.
  const [now, setNow] = useState<Asked | null>(null);
  useLayoutEffect(() => void (asked && setNow(asked)), [asked]);
  // Meanwhile another one may have been asked for.
  const gone = useCallback(() => setNow(how.value), []);
  if (!now) return null;
  return createPortal(<Panel key={now.of} asked={now} open={!!asked} gone={gone} />, document.querySelector(".desk") ?? document.body);
}

/** All of it, one step, or a service that is being connected for that step. */
interface At {
  step?: string;
  connect?: Account;
}
const deep = (at: At) => (at.connect ? 2 : at.step ? 1 : 0);

function Panel({ asked, open, gone }: { asked: Asked; open: boolean; gone: () => void }) {
  const way = WAYS[asked.of];
  const w = useWorld();
  const { route, sets } = useNav();
  const box = useRef<HTMLDivElement>(null);
  const was = useRef<HTMLDivElement>(null);
  const holds = useRef<HTMLDivElement>(null);
  const kept = useRef<Unfolds | null>(null);
  const [at, setAt] = useState<At>({ step: asked.step });
  const [here, setHere] = useState<string | null>(null);
  const dir = useRef<1 | -1 | 0>(0);
  /** Where the signs were before it went one step on. */
  const signs = useRef(new Map<string, DOMRect>());
  const to = (next: At) => {
    dir.current = deep(next) >= deep(at) ? 1 : -1;
    signs.current = new Map([...holds.current!.querySelectorAll<HTMLElement>("[data-sign]")].map((el) => [el.dataset.sign!, el.getBoundingClientRect()]));
    kept.current?.rests();
    setAt(next);
  };
  const latest = useRef({ at, to });
  latest.current = { at, to };
  /** One step back, or away. */
  const back = () => {
    const { at, to } = latest.current;
    if (at.connect) return to({ step: at.step });
    // Whoever came for one step only doesn't want the others.
    if (at.step && !(asked.from && asked.step === at.step)) return to({});
    closeHow();
  };

  /** Where it comes from, and goes back to: what was clicked, or the line. */
  const origin = () => (asked.from?.isConnected ? asked.from : document.querySelector<HTMLElement>(`[data-byline="${asked.of}"]`));
  const high = () => holds.current!.querySelector<HTMLElement>(".how-view:not(.leaves)")!.offsetHeight;
  const tall = useCallback((high: number) => kept.current?.fits(high), []);
  useLayoutEffect(() => {
    const it = (kept.current = new Unfolds(box.current!, was.current!, holds.current!, WIDE));
    let wait = 0;
    let tries = 0;
    const comes = () => {
      const from = origin();
      // The page it belongs to is only just opening.
      if (!from && tries++ < 12) return void (wait = requestAnimationFrame(comes));
      it.open(from, high);
      box.current!.focus({ preventScroll: true });
    };
    comes();
    return () => {
      cancelAnimationFrame(wait);
      it.end();
    };
  }, []);
  useEffect(() => {
    const it = kept.current!;
    if (!open) {
      const had = box.current!.contains(document.activeElement);
      it.close(() => {
        gone();
        const from = origin();
        if (had) (asked.by?.isConnected ? asked.by : from?.matches("button") ? from : from?.querySelector<HTMLElement>("button"))?.focus({ preventScroll: true });
      });
    } else if (it.closing) it.open(origin(), high);
  }, [open]);
  // Somebody asks for a step while it is open already.
  const first = useRef(true);
  useEffect(() => {
    if (!first.current && latest.current.at.step !== asked.step) latest.current.to({ step: asked.step });
    first.current = false;
    if (!asked.find) return;
    setHere(asked.find);
    const wait = window.setTimeout(() => setHere(null), 1900);
    return () => window.clearTimeout(wait);
  }, [asked.n]);

  // Another page has its own.
  const page = useRef(route);
  useEffect(() => {
    // (It may lead to the panel of another page: that one stays.)
    if ((page.current !== route || sets) && how.value?.of === asked.of) closeHow();
  }, [route, sets]);
  useEffect(() => {
    if (!open) return;
    const its = (t: EventTarget | null) => t instanceof Element && !!t.closest(".how, .sheet, .toast, dialog");
    const outside = (e: Event) => !its(e.target) && closeHow();
    const scrolled = (e: Event) => !its(e.target) && e.target instanceof Element && e.target.matches(".pane .scroll") && closeHow();
    const key = (e: KeyboardEvent) => {
      // A menu that lies above it goes first.
      if (document.querySelector(".sheet, dialog[open]")) return;
      if (e.key === "Escape") {
        const on = e.target as HTMLInputElement;
        if (on.matches?.(".seeks input") && on.value) return;
        e.preventDefault();
        e.stopPropagation();
        return back();
      }
      const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
      const on = e.target as HTMLElement;
      if (!by || !box.current?.contains(on) || on.closest("textarea, [role=radiogroup], input[type=range]")) return;
      const all = [...box.current.querySelectorAll<HTMLElement>(".how-view:not(.leaves) :is(.deed-goes, button.who-row, .others button, .how-back)")];
      if (!all.length) return;
      e.preventDefault();
      const now = all.indexOf(document.activeElement as HTMLElement);
      const next = all[now < 0 ? (by > 0 ? 0 : all.length - 1) : (now + by + all.length) % all.length];
      next.focus({ preventScroll: true });
      next.scrollIntoView({ block: "nearest" });
    };
    const again = () => kept.current?.again();
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("scroll", scrolled, true);
    window.addEventListener("keydown", key, true);
    window.addEventListener("resize", again);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("scroll", scrolled, true);
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("resize", again);
    };
  }, [open]);

  const step = at.step ? way.steps.find((s) => s.id === at.step) : undefined;
  const name = at.connect ? `connect ${at.connect}` : (step?.id ?? "all");
  const view = () => {
    if (step?.job && at.connect)
      return (
        <>
          <Head back={() => to({ step: step.id })} sign={`of-${at.connect}`} title={serviceOf(at.connect)!.name} show={<Logo of={at.connect} size={26} lit />} />
          <Body>
            <Connects id={at.connect} job={step.job} done={() => to({})} />
          </Body>
        </>
      );
    if (step) return <Detail s={step} w={w} here={here} back={() => (asked.from && asked.step === step.id ? closeHow() : to({}))} done={() => (asked.from && asked.step === step.id ? closeHow() : to({}))} connect={(id) => to({ step: step.id, connect: id })} />;
    return <All way={way} w={w} open={(id, connect) => to({ step: id, connect })} />;
  };
  return (
    <div ref={box} className="how" role="dialog" aria-label={way.title} tabIndex={-1} data-lens="panel">
      <div ref={was} className="how-was" aria-hidden="true" inert />
      <div ref={holds} className="how-holds">
        <AnimatePresence initial={false}>
          <View key={name} dir={dir.current} signs={signs} tall={tall}>
            {view()}
          </View>
        </AnimatePresence>
      </div>
    </div>
  );
}

/** What is below its edge fades, so one sees that it goes on there. */
function Body({ className, children }: { className?: string; children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null);
  const inner = useRef<HTMLDivElement>(null);
  const look = () => el.current?.toggleAttribute("data-more", el.current.scrollHeight - el.current.clientHeight - el.current.scrollTop > 3);
  useLayoutEffect(() => {
    const seen = new ResizeObserver(look);
    seen.observe(el.current!);
    seen.observe(inner.current!);
    return () => seen.disconnect();
  }, []);
  return (
    <div ref={el} className={cx("how-body", className)} onScroll={look}>
      <div ref={inner}>{children}</div>
    </div>
  );
}

const settle = () => getComputedStyle(document.documentElement).getPropertyValue("--settle").trim() || "ease-out";
/** One page of the panel. The signs fly from where they were on the one before, and the rest comes from the side it was on. */
function View({ dir, signs, tall, children }: { dir: 1 | -1 | 0; signs: { current: Map<string, DOMRect> }; tall: (high: number) => void; children: ReactNode }) {
  const el = useRef<HTMLDivElement>(null);
  const here = useIsPresent();
  useLayoutEffect(() => {
    if (!here) return;
    const seen = new ResizeObserver(() => tall(el.current!.offsetHeight));
    seen.observe(el.current!);
    return () => seen.disconnect();
  }, [here]);
  useLayoutEffect(() => {
    if (!dir) return;
    const own = el.current!;
    const still = calm();
    const ease = settle();
    let i = 0;
    for (const x of own.querySelectorAll<HTMLElement>("[data-in], [data-sign], [data-piece^=name], [data-piece^=does]")) {
      const from = x.dataset.sign && signs.current.get(x.dataset.sign);
      if (from && !still) {
        const to = x.getBoundingClientRect();
        const by = from.width / to.width;
        x.animate([{ transform: `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${by})`, transformOrigin: "0 0" }, { transform: "none", transformOrigin: "0 0" }], { duration: 430, easing: ease });
        continue;
      }
      // Whoever goes back has seen it already.
      const delay = dir > 0 ? Math.min(150, i++ * 13) : Math.min(60, i++ * 5);
      x.animate(
        [
          { opacity: 0, transform: still ? "none" : `translateX(${dir * 20}px)` },
          { opacity: 1, offset: 0.55 },
          { opacity: 1, transform: "none" },
        ],
        { duration: 330, delay, easing: still ? "ease-out" : ease, fill: "backwards" },
      );
    }
    own.querySelector<HTMLElement>(dir > 0 ? ".how-back" : ".deed-goes")?.focus({ preventScroll: true });
  }, []);
  return (
    <motion.div ref={el} className={cx("how-view", !here && "leaves")} exit={{ opacity: 0, transition: { duration: 0.08 } }}>
      {children}
    </motion.div>
  );
}

function Head({ back, sign, piece, title, show, children }: { back: () => void; sign: string; piece?: string; title: string; show: ReactNode; children?: ReactNode }) {
  return (
    <header className="how-head">
      <button type="button" className="how-back" aria-label={`Back from “${title}”`} onClick={back}>
        <span data-in>
          <Back size={15} />
        </span>
        <span className="deed-sign" data-sign={sign} {...(piece ? { "data-piece": piece } : { "data-in": true })}>
          {show}
        </span>
        <b data-in>{title}</b>
      </button>
      {children && <span data-in>{children}</span>}
    </header>
  );
}

// All steps -----------------------------------------------------------------------------------------------------------------------

function All({ way, w, open }: { way: Way; w: World; open: (id: string, connect?: Account) => void }) {
  const choose = useChoose();
  const doer = useDoer();
  const devices = useDevices();
  const list = useRef<HTMLUListElement>(null);
  const microphone = devices.find((d) => d.id === w.settings.audio.input_device && d.id)?.label ?? "";
  const steps = way.steps.filter((s) => !s.when || s.when(w));
  const where = goes(w, way.of);

  // Once, when it opens: what is said goes through all of them.
  useEffect(() => {
    const el = list.current;
    if (!el || calm()) return;
    const all = [...el.querySelectorAll<HTMLElement>(".deed-sign")];
    const top = el.getBoundingClientRect().top;
    const [from, to] = [all[0], all[all.length - 1]].map((x) => {
      const r = x.getBoundingClientRect();
      return r.top - top + r.height / 2;
    });
    const spark = el.querySelector<HTMLElement>(".spark")!;
    const [wait, long] = [300, 760];
    const runs = [
      spark.animate(
        [
          { transform: `translateY(${from}px)`, opacity: 0 },
          { opacity: 1, offset: 0.12 },
          { opacity: 1, offset: 0.86 },
          { transform: `translateY(${to}px)`, opacity: 0 },
        ],
        { delay: wait, duration: long, easing: "cubic-bezier(0.45, 0.1, 0.4, 1)", fill: "both" },
      ),
      ...all.map((x, i) =>
        x.firstElementChild!.animate([{ scale: "1", filter: "brightness(1)" }, { scale: "1.1", filter: "brightness(1.35)", offset: 0.3 }, { scale: "1", filter: "brightness(1)" }], { delay: wait + 60 + ((long - 160) * i) / Math.max(1, all.length - 1), duration: 420, easing: "ease-out" }),
      ),
    ];
    return () => runs.forEach((r) => r.cancel());
  }, []);

  return (
    <Body>
      <ul ref={list} className="deeds">
        <i className="spark" />
        {steps.map((s, i) => {
          const by = s.job ? doer(s.job) : undefined;
          const on = !s.on || s.on(w);
          const place = placeOf(s);
          const next = steps[i + 1] && placeOf(steps[i + 1]);
          const says = s.says?.({ ...w, microphone });
          const opens = !!(s.job || s.cards);
          const value = by ? by.name || "Choose who does it" : says!;
          const does = of(s.does, w);
          return (
            <li key={s.id} className={cx("deed", s.job && "by-model", !on && "is-off")} style={{ "--top": `${place.top}px`, "--size": `${place.size}px`, "--next": `${next?.top ?? 0}px` } as CSSProperties}>
              {next && <i className="thread" data-in />}
              {opens && <button type="button" className="deed-goes" aria-label={`${does} ${by ? `– ${value}` : value}`} onClick={() => open(s.id)} />}
              <span className="deed-sign" data-sign={s.id} {...(s.job || !i ? { "data-piece": `sign-${s.job ?? s.id}` } : { "data-in": true })}>
                <span>{by ? <Sign by={by} size={34} /> : s.sign}</span>
              </span>
              <span className="deed-says">
                <small {...(by ? { "data-piece": `does-${s.job}` } : { "data-in": true })}>{does}</small>
                <b {...(by ? { "data-piece": `name-${s.job}` } : { "data-in": true })} className={cx(by && !by.name && "to-choose")}>
                  <Swap text={value} />
                  {opens && <i {...(by && { "data-late": true })}><Right size={12} /></i>}
                </b>
              </span>
              {s.turn && (
                <span className="deed-turns" data-in>
                  <Switch label={does} checked={on} onChange={(v) => s.turn!(w, v)} />
                </span>
              )}
              {by && on && (by.note || by.level) && (
                <div className="deed-more">
                  {by.note && (
                    <p className={cx("deed-note", by.wrong && "wrong")} data-in>
                      {by.note}
                      {by.fix && <Link onClick={() => (by.model.provider === "local" ? choose(s.job!, by.model) : open(s.id, by.model.provider as Account))}>{by.fix}</Link>}
                    </p>
                  )}
                  {by.level && by.works && <Thinks job={s.job!} level={by.level} can={by.can} />}
                </div>
              )}
            </li>
          );
        })}
      </ul>
      {where && (
        <p className="how-goes" data-in>
          <Swap text={where} />
        </p>
      )}
    </Body>
  );
}

/** How much it thinks before it writes: right below whoever thinks. */
function Thinks({ job, level, can }: { job: Job; level: (typeof LEVELS)[number]["value"]; can: boolean }) {
  const { update } = useWorld();
  if (!can)
    return (
      <p className="deed-note" data-in>
        This model decides by itself how much it thinks.
      </p>
    );
  return (
    <div className="deed-thinks" data-in>
      <p>
        <span>Thinking</span>
        <Swap text={thinksHow(job, level)} />
      </p>
      <Segments label={`Thinking: ${called(level)}`} value={level} set={(v) => update((s) => setLevel(s, job, v))} options={LEVELS} />
    </div>
  );
}

// One step -----------------------------------------------------------------------------------------------------------------------

function Detail({ s, w, here, back, done, connect }: { s: Step; w: World; here: string | null; back: () => void; done: () => void; connect: (id: Account) => void }) {
  const doer = useDoer();
  const on = !s.on || s.on(w);
  const does = of(s.does, w);
  return (
    <>
      <Head back={back} sign={s.id} piece={s.job && `sign-${s.job}`} title={s.title ?? does} show={s.job ? <Sign by={doer(s.job)} size={26} /> : <span>{s.sign}</span>}>
        {s.turn && <Switch label={does} checked={on} onChange={(v) => s.turn!(w, v)} />}
      </Head>
      <Body className={on ? "" : "is-off"}>
        {s.about && (
          <p className="how-about" data-in>
            {s.about}
          </p>
        )}
        {s.job && (
          <Who
            job={s.job}
            done={() => {
              if (!on) s.turn?.(w, true);
              done();
            }}
            connect={connect}
          />
        )}
        {s.cards?.map((c, i) => {
          const rows = Object.entries(c.rows).filter(([, row]) => shown(row, w));
          return (
            rows.length > 0 && (
              <div key={i} className="how-rows">
                {rows.map(([id, row]) => (
                  <div key={id} data-in>
                    <Line id={id} row={row} here={here === id} />
                  </div>
                ))}
              </div>
            )
          );
        })}
      </Body>
    </>
  );
}

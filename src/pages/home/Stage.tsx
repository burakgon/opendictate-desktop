// What OpenDictate does, where it does it: the window of another app, the strip at the lower edge of the screen, and the
// key. Each of the three is played once. Then it is the turn of whoever looks at it, in the same place.

import { AnimatePresence, motion } from "motion/react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent, type MutableRefObject, type PointerEvent, type ReactNode, type RefObject } from "react";
import { Again, Close } from "../../components/icons";
import { Tells } from "../../components/parts";
import { cx } from "../../components/ui";
import { api, useEvent, type HistoryEntry, type Status } from "../../lib/api";
import { sayKey } from "../../lib/keys";
import { useStatus } from "../../lib/live";
import { hazy, quick, soft } from "../../lib/move";
import { isMac } from "../../lib/platform";
import { useStore } from "../../lib/store";
import { light } from "../../lib/theme";
import { calm, every } from "../../lib/tick";
import { Flight, LANDS } from "../../strip/flight";
import { moonOf, murmur, SILENCE, stripIn } from "../../strip/shown";
import type { Strip } from "../../strip/strip";
import { Bar } from "./Bar";
import { Gathering, type Goes } from "./Gathering";
import { EXAMPLES, words, type Example } from "./examples";

export type Way = "dictate" | "change" | "meeting";
/** What happens when somebody presses the key in the picture. */
export interface Hands {
  press: () => void;
  release: () => void;
}
/** What the key looks like while something is shown. */
export type KeyIs = { down: boolean; is?: "words" | "command"; calls?: boolean };

const status = (s: Partial<Status>): Status => ({ phase: "recording", mode: "dictate", message: null, preview: null, session: 1, selection_chars: null, step: null, retryable: false, detail: null, about: "", act: null, hint: null, words: [], ...s });
const SAID = words("um|- so|- let’s|Let’s meet on thursday|- no|- wait|- friday|Friday at ten|ten, and bring the numbers|numbers.");
const TYPED = "Let’s meet on Friday at ten, and bring the numbers.";

/** Seconds, and what happens then. */
type Beat = [number, () => void];

/** Gives the strip and what flies out of it their time, and does what is to be done when it is time for it. */
class Play {
  strip: Strip | null = null;
  private flight: Flight | null = null;
  private t = 0;
  private beats: Beat[] = [];
  private talks: [number, number] = [0, 0];
  /** What happens when the voice leaves the strip. */
  private goes: { to: () => DOMRect; types: () => void; lines: () => DOMRect[]; blue: boolean } | null = null;
  private session = 0;
  private off: (() => void) | null = null;

  constructor(
    private glass: HTMLElement,
    private screen: HTMLElement,
  ) {
    this.strip = stripIn(glass);
    this.strip.still = true;
  }
  tell(s: Partial<Status>) {
    this.strip?.tell(status({ session: this.session, ...s }));
  }
  start(beats: Beat[], talks: [number, number], goes: Play["goes"] = null) {
    this.stop();
    this.session++;
    this.t = 0;
    this.beats = beats;
    this.talks = talks;
    this.goes = goes;
    this.off ??= every(this.step);
  }
  /** It is called off. What is there leaves. */
  stop() {
    this.beats = [];
    this.talks = [0, 0];
    this.goes = null;
    this.flight?.end();
    this.flight = null;
    this.strip?.story.voice.leave();
    this.strip?.story.hide();
  }
  end() {
    this.stop();
    this.off?.();
    this.off = null;
  }
  after(secs: number, does: () => void) {
    this.beats.push([this.t + secs, does]);
    this.beats.sort((a, b) => a[0] - b[0]);
  }
  private step = (_: number, dt: number) => {
    const s = this.strip!;
    this.t += dt;
    while (this.beats.length && this.beats[0][0] <= this.t) this.beats.shift()![1]();
    s.wide = Math.min(560, this.screen.clientWidth - 40);
    s.day = light.value;
    s.step(dt, this.t >= this.talks[0] && this.t < this.talks[1] ? murmur(this.t) : SILENCE);
    const g = this.goes;
    if (g && s.story.voice.doing === "goes") {
      this.goes = null;
      // It only flies on a Mac.
      if (isMac && !calm()) {
        this.flight = new Flight({ from: () => moonOf(s, this.glass), to: g.to(), lines: g.lines, blue: g.blue, dark: !light.value }, this.screen);
        // The text doesn't wait for the light.
        this.after(0.12, g.types);
        this.after(LANDS, () => this.flight?.lands());
      } else this.after(0.16, g.types);
    }
    if (this.flight && !this.flight.step(dt)) {
      this.flight.end();
      this.flight = null;
    }
    if (!this.beats.length && !this.flight && !s.story.voice.there) {
      this.off?.();
      this.off = null;
    }
  };
}

/** The window of another app. */
function Other({ title, rows = [], children }: { title: string; rows?: [string, string][]; children: ReactNode }) {
  return (
    <div className="other">
      <Bar title={title} />
      {rows.map(([what, is]) => (
        <p key={what} className="to-whom">
          <span>{what}:</span> {is}
        </p>
      ))}
      <div className="letter">{children}</div>
    </div>
  );
}

/** A letter that can really be written. */
function Paper({ text, hint, marks, box }: { text: string; hint?: string; marks?: boolean; box: RefObject<HTMLDivElement | null> }) {
  const [some, setSome] = useState(!!text);
  useLayoutEffect(() => {
    const el = box.current!;
    el.textContent = text;
    el.focus({ preventScroll: true });
    if (!marks) return;
    const all = document.createRange();
    all.selectNodeContents(el);
    getSelection()?.removeAllRanges();
    getSelection()?.addRange(all);
  }, []);
  // The one that leaves takes nothing with it.
  return <div ref={(el) => void (el && (box.current = el))} className={cx("paper selectable", !some && "bare")} contentEditable="plaintext-only" suppressContentEditableWarning role="textbox" aria-multiline aria-label="Try it here" data-hint={hint} spellCheck={false} onInput={(e) => setSome(!!e.currentTarget.textContent)} />;
}

const leaves = { initial: { opacity: 0, y: 12, ...hazy(5) }, animate: { opacity: 1, y: 0, ...hazy(0) }, exit: { opacity: 0, ...hazy(5), transition: { duration: 0.12 } }, transition: soft } as const;

/** `example`: which command is shown. `own`: what was dictated here before, to be changed. `onKey`: the key is somewhere
 *  else, and this tells what it does. `onClose`: it can be folded up. */
export function Stage({ way, example: x = EXAMPLES[0], own = "", hands, onKey, onTried, onNext, onClose, still }: { way: Way; example?: Example; own?: string; hands?: MutableRefObject<Hands | null>; onKey?: (k: KeyIs) => void; onTried?: (way: Way, text: string) => void; onNext?: (() => void) | null; onClose?: () => void; /** It doesn't play by itself. */ still?: boolean }) {
  const { settings: s } = useStore();
  const real = useStatus();
  const [screen, glass, spot, paper] = [useRef<HTMLDivElement>(null), useRef<HTMLDivElement>(null), useRef<HTMLSpanElement | null>(null), useRef<HTMLDivElement>(null)];
  const play = useRef<Play>(undefined);
  const [turn, setTurn] = useState(0);
  /** Which of the three things to do it is about, the first is 1. */
  const [step, setStep] = useState(1);
  const [down, setDown] = useState(false);
  /** The text is there, or not yet, or it is the user's turn. */
  const [is, setIs] = useState<"before" | "typed" | "yours">("before");
  const [marks, setMarks] = useState(false);
  const [goes, setGoes] = useState<Goes>("before");
  const [tried, setTried] = useState(false);
  const key = sayKey(s.hotkeys.dictate);

  useEffect(() => {
    const p = (play.current = new Play(glass.current!, screen.current!));
    return () => p.end();
  }, []);

  const yours = useCallback(() => {
    play.current?.stop();
    setDown(false);
    setPlays(undefined);
    // Something is selected already, or the cursor is where it should be.
    setStep(way === "change" ? 2 : 1);
    setMarks(false);
    setIs("yours");
  }, [way, x]);

  useEffect(() => {
    const p = play.current!;
    setTried(false);
    setStep(1);
    setDown(false);
    setMarks(false);
    setIs("before");
    setGoes("before");
    setPlays(undefined);
    if (calm() || (still && !turn) || (way === "change" && own && !turn)) return way === "meeting" ? setGoes("done") : yours();
    const lines = () => [...(spot.current?.getClientRects() ?? [])];
    const first = () => lines()[0] ?? spot.current!.getBoundingClientRect();
    const types = () => {
      setIs("typed");
      setStep(3);
      p.after(way === "change" ? 1.1 : 9, () => setMarks(false));
      p.after(3.4, yours);
    };
    /** The words come while they are said. */
    const understood = (all: typeof SAID, from: number, to: number, mode: Status["mode"] = "dictate"): Beat[] => (s.dictation.live ? all.map((_, i) => [from + ((to - from) * i) / all.length, () => p.tell({ mode, live: all.slice(0, i + 1).map((w) => w.said) })]) : []);
    const tap = (at: number): Beat[] => [
      [at - 0.09, () => setDown(true)],
      [at + 0.05, () => setDown(false)],
    ];
    if (way === "dictate")
      p.start(
        [
          ...tap(0.9),
          [0.91, () => (setPlays("words"), p.tell({}))],
          ...tap(3.95),
          ...understood(SAID, 1.45, 3.7),
          [3.96, () => (setStep(2), setPlays(undefined), p.tell({ phase: "processing", step: "transcribing" }))],
          [4.6, () => p.tell({ phase: "processing", step: "polishing", words: SAID })],
          [5.7, () => p.tell({ phase: "processing", step: "inserting", words: SAID })],
          [5.72, () => p.tell({ phase: "done", message: "Inserted" })],
        ].sort((a, b) => (a[0] as number) - (b[0] as number)) as Beat[],
        [1.3, 3.9],
        { to: first, lines, types, blue: false },
      );
    else if (way === "change")
      p.start(
        [
          [0.7, () => setMarks(!!x.text)],
          [1.5, () => (setStep(2), setDown(true), p.tell({ mode: "pending" }))],
          [1.85, () => (setPlays("command"), p.tell({ mode: "command" }))],
          ...understood(x.asked, 2.5, 4.0, "command"),
          [4.2, () => (setStep(3), setDown(false), setPlays(undefined), p.tell({ phase: "processing", mode: "command", step: "transcribing" }))],
          [4.8, () => p.tell({ phase: "processing", mode: "command", step: "thinking", words: x.asked, selection_chars: x.text.length })],
          [6.3, () => p.tell({ phase: "processing", mode: "command", step: "inserting", words: x.asked })],
          [6.32, () => p.tell({ phase: "done", mode: "command", message: "Inserted" })],
        ],
        [2.4, 4.1],
        { to: first, lines, types, blue: true },
      );
    else
      p.start(
        [
          [0.8, () => (setGoes("talks"), p.tell({ phase: "notice", message: "Recording", detail: "Let everyone know.", about: "recording" }))],
          [2.0, () => setStep(2)],
          [5.0, () => p.strip?.hide()],
          [5.3, () => (setStep(3), setGoes("done"))],
        ],
        [0, 0],
      );
  }, [way, x, turn]);

  // Somebody uses the real key: from now on it is about that.
  const busyNow = real?.phase === "recording" || real?.phase === "processing";
  useEffect(() => {
    if (way === "meeting" || !busyNow) return;
    if (is !== "yours") yours();
    // It says what comes next.
    setStep(way === "change" ? 3 : 2);
  }, [busyNow]);
  useEvent<HistoryEntry | null>("od://history", (e) => {
    if (!e || way === "meeting" || (e.kind === "dictation") !== (way === "dictate")) return;
    if (!paper.current?.contains(document.activeElement) && document.activeElement !== paper.current) return;
    setStep(3);
    setTried(true);
    onTried?.(way, e.text);
  });

  // The key in the picture does what the real one does: tapped it starts and ends, held it is a command.
  const [held, setHeld] = useState(false);
  const since = useRef(0);
  const press = () => {
    since.current = performance.now();
    setHeld(true);
    if (is !== "yours") yours();
    if (way === "change" && !busyNow) void api.trigger("command");
  };
  const release = () => {
    if (!held) return;
    setHeld(false);
    const long = performance.now() - since.current > 600;
    if (way === "dictate") void api.trigger("dictate");
    else if (long || real?.phase === "recording") void api.trigger("stop");
  };
  if (hands) hands.current = way === "meeting" ? null : { press, release };
  useEffect(() => () => void (hands && (hands.current = null)), []);
  // The demonstration presses the key as well.
  const [plays, setPlays] = useState<KeyIs["is"]>(undefined);
  const calls = is === "yours" && !busyNow && !tried && way !== "meeting";
  useEffect(() => onKey?.({ down: down || held, is: is === "yours" ? undefined : plays, calls }), [down, held, plays, is, calls]);

  // "Show it again" is about the letter it began with.
  const text = way === "change" ? (turn ? x.text : own || x.text) : "";
  const fresh = way === "change" && !text;
  const steps: Record<Way, ReactNode[]> = {
    dictate: [<>Tap {key} and speak</>, "Tap again to finish", "It’s typed at your cursor"],
    change: fresh ? ["Put the cursor there", <>Hold {key} and say what you want</>, "Let go, and it’s written"] : ["Select some text", <>Hold {key} and say how</>, "Let go, and it’s changed"],
    meeting: ["Press Record", "Talk as always", "Read what came of it"],
  };
  const mail = way === "dictate" ? EXAMPLES[0] : x;
  // Whoever clicks into the letter wants to write in it. The first click only ends the demonstration.
  const ends = useRef(false);
  const clicks = (e: PointerEvent | MouseEvent, first: boolean) => {
    const at = e.target as Element;
    if (way === "meeting" || at.closest(".stage-does")) return;
    if (first) {
      ends.current = is !== "yours";
      if (ends.current) yours();
    } else if (ends.current || !paper.current?.contains(at)) {
      e.preventDefault();
      paper.current?.focus({ preventScroll: true });
    }
  };
  return (
    <div className="stage">
      <div ref={screen} className="monitor" onPointerDown={(e) => clicks(e, true)} onMouseDown={(e) => clicks(e, false)}>
        <AnimatePresence initial={false} mode="popLayout">
          <motion.div key={way === "meeting" ? "call" : "letter"} className="scene" {...leaves}>
            {way === "meeting" ? (
              <Gathering goes={goes} />
            ) : (
              <Other
                title="New Message"
                rows={[
                  ["To", mail.to],
                  ["Subject", way === "dictate" || (own && text === own && is === "yours") ? "Friday" : mail.subject],
                ]}
              >
                <p>{mail.hello}</p>
                <AnimatePresence initial={false} mode="popLayout">
                  <motion.div key={`${way}${x.id}${turn}${is}`} {...(is === "typed" ? { exit: leaves.exit } : { ...leaves, initial: { opacity: 0 }, animate: { opacity: 1 } })}>
                    {is === "yours" ? (
                      <>
                        <Paper box={paper} text={text} marks={!!text} hint={fresh ? `Your turn: hold ${key} and say what you want` : `Your turn: tap ${key} and speak`} />
                        {!!text && !tried && (
                          <p className="for-example">
                            Your turn: hold {key} and say “{text === own ? "make it friendlier" : x.asked.map((w) => w.said).join(" ")}”, for example.
                          </p>
                        )}
                      </>
                    ) : (
                      <p>
                        <span ref={(el) => void (el && (spot.current = el))} className={cx("spot", is === "typed" ? way === "change" && "changed" : marks && "chosen")}>
                          {is === "typed" ? (way === "change" ? x.made : TYPED) : way === "change" ? x.text : ""}
                        </span>
                        {(way === "dictate" || is === "typed" || !x.text) && <i className="caret" />}
                      </p>
                    )}
                  </motion.div>
                </AnimatePresence>
              </Other>
            )}
          </motion.div>
        </AnimatePresence>
        <div ref={glass} className="glass" />
        <span className="stage-does">
          {is === "yours" || goes === "done" ? (
            <Tells text="Show it again" at="end">
              <button type="button" className="icon" aria-label="Show it again" onClick={() => setTurn((n) => n + 1)}>
                <Again />
              </button>
            </Tells>
          ) : null}
          {onClose && (
            <Tells text="Hide" at="end">
              <button type="button" className="icon" aria-label="Hide" onClick={onClose}>
                <Close />
              </button>
            </Tells>
          )}
        </span>
      </div>
      <div className="under">
        <ol className="steps" aria-live="polite">
          {steps[way].map((what, i) => (
            <motion.li key={`${way}${fresh}${i}`} className={cx(i + 1 === step && "on", i + 1 < step && "was")} initial={{ opacity: 0, x: -8 }} animate={{ opacity: 1, x: 0 }} transition={{ ...quick, delay: 0.04 * i }}>
              {what}
            </motion.li>
          ))}
        </ol>
        {/* The button for meetings is above, wherever this is shown. */}
        {way !== "meeting" && tried && onNext ? (
          <motion.span initial={{ opacity: 0, x: 10 }} animate={{ opacity: 1, x: 0 }} transition={soft}>
            <button type="button" className="press strong" onClick={onNext}>
              {way === "dictate" ? "Now change it by voice" : "Next: meetings"}
            </button>
          </motion.span>
        ) : null}
      </div>
    </div>
  );
}

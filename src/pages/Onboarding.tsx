// The very first start. One moon goes with it from the beginning to the end: every step lights a
// part of it, and when it is full, everything is ready.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useId, useLayoutEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import person from "../art/person.png";
import { ContinueWithChatGpt, letChatGpt, useSignIn, Welcome } from "../components/ChatGpt";
import { arrows } from "../components/controls";
import { Glow } from "../components/Glow";
import { Back, Mic, Typing } from "../components/icons";
import { Logo } from "../components/logos";
import { percent } from "../components/ModelPicker";
import { Moon, upTo, type Goal } from "../components/Moon";
import { AboutKey, KeyField, sends, useKey, Ways, type Way } from "../components/Online";
import { Swap } from "../components/parts";
import { Button, cx, IconButton, Link } from "../components/ui";
import { api, useEvent, type Account } from "../lib/api";
import { doing, recommended, size, TEXT } from "../lib/catalog";
import { isEnter } from "../lib/keys";
import { useLocal } from "../lib/live";
import { quick, rise, soft } from "../lib/move";
import { isLinux, isMac } from "../lib/platform";
import { failed, say } from "../lib/say";
import { serviceOf, servicesFor, type Kind } from "../lib/services";
import { useStore, useUsable } from "../lib/store";
import { nightfall, type Place } from "../lib/theme";
import { calm } from "../lib/tick";
import { useGive } from "../lib/writers";
import { First } from "./home/First";
import { Turned } from "./how/Dictate";
import { Fine } from "./settings/General";

type Step = "hello" | "allow" | "speech" | "text" | "try";

/** Somebody speaks, far away. */
const speaks: Goal = (i, n, t) => {
  const y = (2 * i) / (n - 1) - 1;
  const v = 0.5 + 0.5 * Math.sin(t * 1.15 + i * 0.55) * Math.sin(t * 0.43 + i * 0.21 + 2);
  return { v: 0.42 + 0.58 * v, a: 0.96 - 0.3 * Math.abs(y) };
};

/** Something the system has to allow. */
function Allow({ name, hint, icon, is, children }: { name: string; hint: string; icon: ReactNode; is: boolean; children: ReactNode }) {
  return (
    <div className="line-of">
      <span className="glyph">{icon}</span>
      <div className="says">
        <b>{name}</b>
        <p>
          <Swap text={hint} />
        </p>
      </div>
      <div className="does">
        <AnimatePresence mode="popLayout" initial={false}>
          <motion.span key={String(is)} initial={{ opacity: 0, scale: 0.8 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.8, transition: { duration: 0.1 } }} transition={quick}>
            {is ? <Fine>Allowed</Fine> : children}
          </motion.span>
        </AnimatePresence>
      </div>
    </div>
  );
}

/** What has to be allowed on this system before it can work. */
function Permissions({ mic, type }: { mic: boolean; type: boolean }) {
  const { system, refreshSystem } = useStore();
  const env = system?.environment;
  const [asked, setAsked] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    const id = window.setInterval(refreshSystem, 1000);
    return () => window.clearInterval(id);
  }, [refreshSystem]);
  if (!env) return null;
  const refused = env.microphone === "denied" || env.microphone === "restricted";
  const typing = isMac ? env.accessibility : env.uinput_access && env.input_access;
  const onLinux = async () => {
    setBusy(true);
    try {
      say(await api.fixPermissions(true));
      await refreshSystem();
    } catch (e) {
      failed(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="card">
      {mic && (
        <Allow name="Microphone" hint={refused ? "Switch on OpenDictate under Microphone in System Settings." : "So it can hear you."} icon={<Mic />} is={env.microphone === "granted"}>
          <Button onClick={() => (refused ? api.openPrivacySettings("microphone") : api.requestPermission("microphone")).then(refreshSystem, failed)}>{refused ? "Open System Settings" : "Allow"}</Button>
        </Allow>
      )}
      {type && (
        <Allow
          name="Typing in other apps"
          hint={isMac ? (asked && !typing ? "Switch on OpenDictate in System Settings." : "So your words appear where your cursor is.") : env.relogin_required ? "Log out and in again, and it works." : "So your words appear where your cursor is. You’re asked for your password once."}
          icon={<Typing />}
          is={typing}
        >
          {isMac ? (
            <Button
              onClick={() => {
                (asked ? api.openPrivacySettings("accessibility") : api.requestPermission("accessibility")).then(refreshSystem, failed);
                setAsked(true);
              }}
            >
              <Swap text={asked ? "Open System Settings" : "Allow"} />
            </Button>
          ) : (
            <Button busy={busy} onClick={onLinux}>
              Allow
            </Button>
          )}
        </Allow>
      )}
    </div>
  );
}

/** A key for one service. The rest can wait. */
function Connect({ kind, done, back }: { kind: Kind; done: () => void; back: () => void }) {
  const { settings } = useStore();
  const give = useGive();
  const all = servicesFor(kind).filter((s) => s.id !== "chatgpt");
  const [id, setId] = useState<Account>(() => all.find((s) => s.id !== "chatgpt" && settings.providers[s.id as "groq"].api_key)?.id ?? all[0].id);
  const over = useRef(done);
  over.current = done;
  const k = useKey(id, (own) => give(id, kind, own));
  useEffect(() => {
    if (k.is !== "yes") return;
    const wait = window.setTimeout(() => over.current(), 650);
    return () => window.clearTimeout(wait);
  }, [k.is]);
  const ring = useId();
  /** Whoever points at one pastes a key next. Whoever comes with the arrows goes on from there. */
  const take = (to: Account, e: MouseEvent<HTMLButtonElement>) => {
    if (k.is) return;
    setId(to);
    if (e.detail) e.currentTarget.closest(".connects")?.querySelector("input")?.focus();
  };
  return (
    <div className="as-is" onKeyDown={(e) => sends(e, k)}>
      <h1>Choose a service</h1>
      <p className="in-line">
        <Swap text={serviceOf(id)![kind]!.more} />
      </p>
      <div className="connects">
        <div className="services" role="radiogroup" aria-label="Service" onKeyDown={arrows}>
          {all.map((x) => (
            <button key={x.id} type="button" role="radio" aria-checked={x.id === id} tabIndex={x.id === id ? 0 : -1} className={cx(x.id === id && "on")} onClick={(e) => take(x.id, e)}>
              <Logo of={x.id} size={40} lit={x.id === id} />
              <span>{x.short ?? x.name}</span>
              {x.id === id && <motion.span layoutId={ring} className="picked" transition={quick} />}
            </button>
          ))}
        </div>
        <div className="key-of">
          <KeyField key={id} k={k} />
          <AboutKey k={k} />
        </div>
      </div>
      <div className="ways">
        <button type="button" className={cx("push", k.is === "asks" && "waits")} disabled={!k.can} onClick={() => k.send()}>
          <Swap text={k.is === "asks" ? "Checking…" : k.is ? "It works" : "Connect"} />
        </button>
        <button type="button" className="text-button" onClick={back}>
          Back
        </button>
      </div>
    </div>
  );
}

/** How much of the window is sky, in percent. The steps need the same room in every window, and
 *  what is left over is sky rather than holes between them. */
function useSky(): number {
  const measure = () => Math.round(Math.max(24, Math.min(52, 100 - 47600 / window.innerHeight)));
  const [sky, set] = useState(measure);
  useEffect(() => {
    const onResize = () => set(measure());
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  return sky;
}

/** What becomes of what somebody says, again and again: it is said, what is too much goes, and it
 *  is typed. */
function Tidies() {
  const [[round, at], set] = useState<[number, number]>([0, calm() ? 3 : 0]);
  useEffect(() => {
    if (calm()) return;
    const t = window.setTimeout(() => set(([r, n]) => (n === 3 ? [r + 1, 0] : [r, n + 1])), [2500, 500, 620, 5400][at]);
    return () => window.clearTimeout(t);
  }, [at]);
  return <Turned key={round} tidy step={at} />;
}

export function Onboarding({ onDone }: { onDone: (from?: Place) => void }) {
  useLayoutEffect(nightfall, []);
  const { settings, update, system } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const give = useGive();
  const { status: gpt } = useSignIn();
  const sky = useSky();
  const env = system?.environment;

  // Once shown, a step stays: what has been allowed must not make it vanish.
  const needs = useRef({ mic: false, type: false }).current;
  if (env && isMac) {
    needs.mic ||= env.microphone !== "granted";
    needs.type ||= !env.accessibility;
  }
  if (env && isLinux) needs.type ||= !env.uinput_access || !env.input_access;
  const steps = (["hello", "allow", "speech", "text", "try"] as Step[]).filter((s) => s !== "allow" || needs.mic || needs.type);
  const [step, setStep] = useState<Step>("hello");
  const at = steps.indexOf(step);
  /** What a service is being chosen for. */
  const [asks, setAsks] = useState<Kind | null>(null);
  const [tried, setTried] = useState(false);
  const show = (to: Step) => {
    setAsks(null);
    setStep(to);
  };
  const next = () => show(steps[at + 1]);
  const open = (e: MouseEvent<HTMLButtonElement>) => {
    const button = e.currentTarget.getBoundingClientRect();
    onDone({ x: button.left + button.width / 2, y: button.top + button.height / 2 });
  };
  useEvent("od://history", () => step === "try" && setTried(true));

  const allowed = (!needs.mic || env?.microphone === "granted") && (!needs.type || (isMac ? !!env?.accessibility : !!env?.uinput_access && !!env?.input_access));

  // Here or online. Whoever closed the window halfway finds what they had chosen.
  const stt = settings.dictation.stt;
  const [way, setWay] = useState<Way>(() => (stt.provider !== "local" && usable(stt) ? "online" : "here"));
  const best = recommended(local, settings.dictation.language);
  const isHere = best?.state === "here";
  const load = () => {
    if (!best) return;
    update((s) => void (s.dictation.stt = s.meetings.stt = { provider: "local", model: best.id }));
    api.localFetch(best.id, ["dictation", "meetings"]).catch(failed);
    next();
  };
  const awaited = stt.provider === "local" ? local.find(stt.model) : undefined;
  const coming = awaited && awaited.state !== "here" ? awaited : undefined;
  const loaded = at <= steps.indexOf("speech") ? 0 : coming ? coming.done / coming.size : 1;

  // Who writes: the user's ChatGPT plan, or the service whose key is there already.
  const signedIn = gpt?.access === "ready";
  const other = servicesFor("text").find((s) => s.id !== "chatgpt" && usable({ provider: s.id }));
  const own = other?.id === "custom";
  const otherName = own ? "your server" : (other?.short ?? other?.name);
  const asked = useRef(false);
  if (gpt?.signing_in) asked.current = true;
  // Whoever has just signed in is told what the plan is used for. Then it goes on.
  useEffect(() => {
    if (step !== "text" || asks || !asked.current || !signedIn || !gpt.welcomed) return;
    // Only this once: whoever comes back to this page stays on it.
    asked.current = false;
    next();
  }, [step, asks, signedIn, gpt?.welcomed]);
  const tidies = () => {
    update((s) => void (s.dictation.polish = true));
    next();
  };
  const notNow = () => {
    // Nobody is asked for what nobody wants. It can be chosen at any time.
    update((s) => {
      if (!usable(s.dictation.polish_model)) s.dictation.polish_model = { provider: "", model: "" };
      if (!usable(s.command.llm)) s.command.llm = { provider: "", model: "" };
      if (!usable(s.meetings.llm)) s.meetings.llm = { provider: "", model: "" };
    });
    next();
  };
  const writes = TEXT.some((j) => usable(doing(settings, j)));

  const lit = (at > steps.indexOf("speech") || (step === "speech" && allowed) ? 0.18 : 0) + loaded * 0.5 + (step === "try" ? 0.12 : 0) + (tried ? 0.2 : 0);

  // Return does what the big button does.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!isEnter(e) || e.shiftKey || e.defaultPrevented) return;
      if ((e.target as HTMLElement).closest("textarea, input, button, dialog") || document.querySelector("dialog[open]")) return;
      e.preventDefault();
      box.current?.querySelector<HTMLButtonElement>(".push:not(:disabled)")?.click();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  const hello = step === "hello";
  return (
    <div ref={box} className={cx("setup", hello && "hello")}>
      <Welcome />
      <motion.div className="sky" data-tauri-drag-region initial={false} animate={{ height: `${hello ? 61 : step === "try" ? Math.min(sky, 25) : sky}%` }} transition={soft}>
        <Glow strong={hello} />
        <motion.span className="orb" initial={{ opacity: 0, scale: 1.12 }} animate={{ opacity: 1, scale: hello ? 1 : step === "try" ? 0.36 : sky > 36 ? 0.5 : 0.38 }} transition={{ ...soft, stiffness: 210, damping: 27, opacity: { duration: 0.8 } }} aria-hidden="true">
          <Moon size={300} rows={hello ? 21 : 15} goal={hello ? speaks : upTo(Math.min(1, lit))} of={hello ? "hello" : lit} live={hello} opens step={hello ? 0.035 : 0.02} dark={0.11} stiff={hello ? 60 : 120} />
        </motion.span>
        <AnimatePresence>
          {hello && <motion.img src={person} alt="" className="stands" draggable={false} initial={{ opacity: 0, y: 14 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, scale: 0.9, transition: { duration: 0.26 } }} transition={{ duration: 1.1, delay: 0.35, ease: [0.2, 0.8, 0.2, 1] }} />}
        </AnimatePresence>
        <AnimatePresence>
          {coming && coming.state !== "missing" && at > steps.indexOf("speech") && (
            <motion.small className="comes" role="status" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
              {coming.state === "trying" ? "Trying it out…" : `Downloading, ${percent(coming)}`}
            </motion.small>
          )}
        </AnimatePresence>
      </motion.div>
      {!hello && !asks && (
        <IconButton label="Back" className="to-before" onClick={() => show(steps[at - 1])}>
          <Back size={18} />
        </IconButton>
      )}
      <AnimatePresence mode="wait" initial={false}>
        <motion.div key={step + (asks ?? "")} className="step" initial={{ opacity: 0, x: 22 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: -22, transition: { duration: 0.13 } }} transition={soft}>
          {step === "hello" && (
            <>
              <h1>Speak instead of typing</h1>
              <p>OpenDictate types what you say, in any app. It also takes notes in your meetings.</p>
              <div className="ways">
                <button type="button" className="push" onClick={next}>
                  Get started
                </button>
              </div>
            </>
          )}
          {step === "allow" && (
            <>
              <h1>{needs.mic && needs.type ? "OpenDictate needs two permissions" : "OpenDictate needs one permission"}</h1>
              <Permissions mic={needs.mic} type={needs.type} />
              <div className="ways">
                <button type="button" className="push" disabled={!allowed} onClick={next}>
                  Continue
                </button>
                {!allowed && (
                  <button type="button" className="text-button" onClick={next}>
                    Not now
                  </button>
                )}
              </div>
            </>
          )}
          {asks && <Connect kind={asks} done={asks === "text" ? tidies : next} back={() => setAsks(null)} />}
          {step === "speech" && !asks && (
            <>
              <h1>On this {isMac ? "Mac" : "computer"} or online?</h1>
              <p className="in-line">Your speech can become text in either place. You can change it at any time.</p>
              <Ways tall value={way} set={setWay} download={!isHere} />
              <div className="ways">
                <button type="button" className="push" disabled={way === "here" && !best} onClick={() => (way === "here" ? load() : setAsks("speech"))}>
                  <Swap text={way === "online" ? "Choose a service" : isHere ? "Continue" : `Download${best ? ` (${size(best.size - best.done)})` : ""}`} />
                </button>
                {way === "online" && stt.provider !== "local" && usable(stt) && (
                  <button type="button" className="text-button" onClick={next}>
                    Go on with {serviceOf(stt.provider)?.name}
                  </button>
                )}
              </div>
            </>
          )}
          {step === "text" && !asks && (
            <>
              <h1>{other && !signedIn ? `${own ? "Your server" : otherName} can tidy up your words, too` : "Let ChatGPT tidy up your words"}</h1>
              <p>
                {other && !signedIn
                  ? `It also writes your meeting summaries.${own ? "" : " The key you just added is all it takes."}`
                  : `It also writes your meeting summaries. Only the text is sent${stt.provider === "local" ? ", never your voice" : ""}. Your ChatGPT plan is all you need.`}
              </p>
              <Tidies />
              <div className="ways">
                {signedIn ? (
                  <button type="button" className="push" onClick={() => (update(letChatGpt()), next())}>
                    Use ChatGPT
                  </button>
                ) : other ? (
                  <button type="button" className="push" onClick={() => give(other.id, "text").then(tidies, failed)}>
                    Use {otherName}
                  </button>
                ) : (
                  <ContinueWithChatGpt push />
                )}
                <div className="or">
                  {other && !signedIn && <ContinueWithChatGpt text />}
                  {(!other || signedIn) && (
                    <button type="button" className="text-button" onClick={() => (gpt?.signing_in && api.chatgptCancel(), setAsks("text"))}>
                      Use another service
                    </button>
                  )}
                  <button type="button" className="text-button" onClick={() => (gpt?.signing_in ? api.chatgptCancel() : notNow())}>
                    {gpt?.signing_in ? "Cancel" : writes ? "Leave it as it is" : "Not now"}
                  </button>
                </div>
              </div>
            </>
          )}
          {step === "try" && (
            <>
              <h1>
                <Swap text={tried ? "That’s all there is to it" : coming ? "Nearly there" : "Now try it"} />
              </h1>
              <div className={cx("tries", coming && "soon")}>
                <First waits={!!coming} />
                {coming?.state === "missing" ? (
                  <p className="hint">
                    <span className="wrong">{coming.problem ?? `${coming.name} isn’t here yet.`}</span> <Link onClick={() => api.localFetch(coming.id, ["dictation", "meetings"]).catch(failed)}>Try again</Link>
                  </p>
                ) : (
                  coming && <p className="hint">You can try it as soon as the download is done. It goes on while you look around.</p>
                )}
              </div>
              <div className="ways">
                {tried || coming ? (
                  <motion.button type="button" className="push" onClick={open} {...rise(0)}>
                    Open OpenDictate
                  </motion.button>
                ) : (
                  <button type="button" className="text-button" onClick={open}>
                    Skip
                  </button>
                )}
              </div>
            </>
          )}
        </motion.div>
      </AnimatePresence>
      <div className="dots" aria-hidden="true">
        {steps.slice(1).map((s, i) => (
          <i key={s} className={cx(at === i + 1 ? "on" : at > i + 1 && "was")} />
        ))}
      </div>
    </div>
  );
}

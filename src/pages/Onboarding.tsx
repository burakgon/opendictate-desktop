import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ContinueWithChatGpt, letChatGpt, Welcome } from "../components/ChatGpt";
import { Hello } from "../components/Hello";
import { Logo, Tick } from "../components/icons";
import { percent } from "../components/ModelPicker";
import { Page } from "../components/Page";
import { Area, Button, cx, Link, Pick, Secret, Text, useSay } from "../components/ui";
import { api, errorText, useEvent, type Account, type ModelRef, type Settings } from "../lib/api";
import { firstModel, localNote, recommended, size } from "../lib/catalog";
import { isEnter } from "../lib/keys";
import { useChatGpt, useLocal } from "../lib/live";
import { computer, isMac, trayName } from "../lib/platform";
import { useStore, useUsable } from "../lib/store";
import { writeWith, writing } from "../lib/writers";
import { HowTo } from "./Dictations";
import { Meter } from "./settings/Microphone";
import { Load } from "./settings/Models";
import { Below } from "./settings/parts";

type Step = "start" | "speech" | "text" | "microphone" | "typing" | "try";
const NAMES: Record<Step, string> = { start: "Welcome", speech: "Speech", text: "Text", microphone: "Microphone", typing: "Typing", try: "Try it" };

type Speech = "local" | Exclude<Account, "chatgpt" | "anthropic" | "gemini">;
type Writer = Account | "nobody";

const KEYS: Record<Exclude<Account, "chatgpt">, { name: string; hint: string }> = {
  openrouter: { name: "OpenRouter", hint: "One key for nearly all models. An hour of meetings costs about ten cents." },
  groq: { name: "Groq", hint: "Very quick, with a free allowance, but doesn’t tell voices apart." },
  openai: { name: "OpenAI", hint: "With a key from platform.openai.com." },
  mistral: { name: "Mistral", hint: "Voxtral, from Europe." },
  anthropic: { name: "Anthropic", hint: "Claude, with a key from console.anthropic.com." },
  gemini: { name: "Gemini", hint: "With a key from Google AI Studio." },
  custom: { name: "My own server", hint: "Ollama, LM Studio, LocalAI, speaches: anything that speaks OpenAI’s protocol." },
};

/** Of those that are mostly there for speech: how they write. */
const WRITES: Partial<typeof KEYS> = {
  groq: { name: "Groq", hint: "Open models, and very quick." },
  mistral: { name: "Mistral", hint: "Models from Europe." },
};

/** One of several ways, with what it needs below it. */
function Way({ name, hint, on, choose, children }: { name: string; hint: ReactNode; on: boolean; choose: () => void; children?: ReactNode }) {
  return (
    <div className="set way">
      <button type="button" role="radio" aria-checked={on} className="opener" onClick={choose}>
        <div>
          <b>{name}</b>
          <p>{hint}</p>
        </div>
        <span className="box">
          <Tick />
        </span>
      </button>
      {children && <Below open={on}>{children}</Below>}
    </div>
  );
}

/** The key of a provider, or the address of a server. */
function KeyOf({ id, problem, onChange }: { id: Exclude<Account, "chatgpt">; problem: string | null; onChange: () => void }) {
  const { settings, update, providers } = useStore();
  const info = providers.find((p) => p.id === id);
  const own = settings.providers[id];
  return (
    <>
      <div className="fields">
        {id === "custom" && (
          <Text
            aria-label="Address"
            value={own.base_url}
            placeholder={info?.base_url}
            onChange={(e) => {
              onChange();
              update((s) => void (s.providers.custom.base_url = e.target.value));
            }}
          />
        )}
        <Secret
          label="Key"
          value={own.api_key}
          placeholder={id === "custom" ? "Key, if it needs one" : `Paste the key${info?.key_hint ? `, ${info.key_hint}` : ""}`}
          onChange={(v) => {
            onChange();
            update((s) => void (s.providers[id].api_key = v));
          }}
        />
        {info?.key_url && !own.api_key && <Button onClick={() => openUrl(info.key_url)}>Get a key</Button>}
      </div>
      {problem && <p className="rec">{problem}</p>}
    </>
  );
}

export function Onboarding({ onDone }: { onDone: () => void }) {
  const { settings, update, system, refreshSystem } = useStore();
  const usable = useUsable();
  const chatgpt = useChatGpt();
  const local = useLocal();
  const say = useSay();
  const env = system?.environment;
  // Once shown, the step stays: granting the permission must not make it vanish.
  const needsTyping = useRef(false);
  if (isMac && env && !env.accessibility) needsTyping.current = true;
  if (env?.os === "linux" && (!env.uinput_access || !env.input_access)) needsTyping.current = true;
  const steps = (["start", "speech", "text", "microphone", "typing", "try"] as Step[]).filter((s) => s !== "typing" || needsTyping.current);
  const [step, setStep] = useState<Step>("start");
  const at = steps.indexOf(step);
  const [checking, setChecking] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  // Which key is being tried out. Whoever changes anything meanwhile doesn't want that any more.
  const trial = useRef(0);
  const change = <A extends unknown[]>(f: (...a: A) => void) => (...a: A) => {
    trial.current++;
    setChecking(false);
    setProblem(null);
    f(...a);
  };
  const show = change(setStep);
  const next = () => (at === steps.length - 1 ? onDone() : show(steps[at + 1]));

  // Who turns speech into text: a model on this computer, or a provider and its key. Whoever
  // closed the window halfway finds what they had chosen.
  const [speech, setSpeech] = useState<Speech>(() => {
    const now = settings.dictation.stt;
    return usable(now) && KEYS[now.provider as "groq"] ? (now.provider as Speech) : "local";
  });
  const best = recommended(local, settings.dictation.language);
  const [other, setOther] = useState<string | null>(settings.dictation.stt.provider === "local" ? settings.dictation.stt.model : null);
  const model = local.find(other ?? best?.id ?? "");
  // Who writes: the user's ChatGPT plan is the first choice of whoever has one, and otherwise the
  // provider whose key is there already.
  const signedIn = chatgpt?.access === "ready";
  const [picked, setWriter] = useState<Writer | null>(() => {
    const now = settings.meetings.llm;
    return !now.provider ? "nobody" : usable(now) ? (now.provider as Writer) : null;
  });
  const writer: Writer = picked ?? (signedIn || speech === "local" ? "chatgpt" : speech);
  const setUp = (id: Speech | Writer) => id === "nobody" || (id === "local" ? !!model : id === "chatgpt" ? signedIn : usable({ provider: id }));

  /** Tries out the key of a provider, and then gives it something to do. */
  const connect = async (id: Exclude<Account, "chatgpt">, use: () => Promise<(s: Settings) => void>) => {
    const own = settings.providers[id];
    const mine = ++trial.current;
    setChecking(true);
    setProblem(null);
    try {
      await api.testProvider(id, own.api_key, own.base_url);
      const give = await use();
      if (trial.current !== mine) return;
      update(give);
      next();
    } catch (e) {
      if (trial.current !== mine) return;
      setChecking(false);
      setProblem(errorText(e));
    }
  };
  const speechDone = () => {
    if (speech !== "local")
      return connect(speech, async () => (s) => {
        s.dictation.stt = { provider: speech, model: firstModel("dictation", speech) };
        s.meetings.stt = { provider: speech, model: firstModel("meeting_speech", speech) };
      });
    if (!model) return;
    const chosen: ModelRef = { provider: "local", model: model.id };
    update((s) => {
      s.dictation.stt = chosen;
      s.meetings.stt = chosen;
    });
    api.localFetch(model.id, ["dictation", "meetings"]).catch((e) => say(errorText(e), true));
    next();
  };
  const textDone = () => {
    // From now on it doesn't depend on who turns speech into text.
    setWriter(writer);
    if (writer === "nobody") update((s) => void (s.dictation.polish_model = s.command.llm = s.meetings.llm = { provider: "", model: "" }));
    // Whoever has just signed in has chosen there what the plan is used for.
    else if (writer === "chatgpt") !writing(settings).some((m) => m.provider === "chatgpt") && update(letChatGpt());
    else return connect(writer, () => writeWith(writer));
    next();
  };

  // The permission to type is given elsewhere.
  useEffect(() => {
    if (step !== "typing") return;
    const id = window.setInterval(refreshSystem, 1000);
    return () => window.clearInterval(id);
  }, [step, refreshSystem]);
  const [granting, setGranting] = useState(false);
  const typing = isMac ? !!env?.accessibility : !!env?.uinput_access && !!env?.input_access;
  const allow = async () => {
    setGranting(true);
    try {
      if (isMac) await api.requestPermission("accessibility");
      else say(await api.fixPermissions(true));
      await refreshSystem();
    } catch (e) {
      say(errorText(e), true);
    } finally {
      setGranting(false);
    }
  };

  const [tried, setTried] = useState(false);
  const [text, setText] = useState("");
  useEvent("od://history", () => step === "try" && setTried(true));
  // What the user has chosen may still be on its way.
  const stt = settings.dictation.stt;
  const awaited = stt.provider === "local" ? local.find(stt.model) : undefined;
  const coming = awaited && awaited.state !== "here" ? awaited : undefined;

  const [bySpeech, byWriter] = [(v: Speech) => change(() => setSpeech(v)), (v: Writer) => change(() => setWriter(v))];
  const keys = <T extends string>(ids: (Exclude<Account, "chatgpt"> & T)[], now: T, choose: (v: T) => () => void, about: Partial<typeof KEYS> = {}) =>
    ids.map((id) => (
      <Way key={id} name={KEYS[id].name} hint={`${about[id] && usable({ provider: id }) ? "With the key you have given. " : ""}${(about[id] ?? KEYS[id]).hint}`} on={now === id} choose={choose(id)}>
        <KeyOf id={id} problem={problem} onChange={change(() => {})} />
      </Way>
    ));

  const page: Record<Step, { title: string; lead: ReactNode; body?: ReactNode; go: string; act?: () => void; ready?: boolean; later?: boolean }> = {
    start: {
      title: "OpenDictate writes down what is said",
      lead: "What you say, typed into any app. What you want done with a text, spoken instead of typed. And meetings: who said what, what was decided, and who does what by when.",
      body: <Hello />,
      go: "Set it up",
    },
    speech: {
      title: "Who should turn speech into text?",
      lead: `A model on this ${computer} costs nothing, works without the internet, and what you say stays here. A provider spares you the download.`,
      body: (
        <div className="card" role="radiogroup" aria-label="Who should turn speech into text?">
          <Way
            name={`This ${computer}`}
            hint={model ? `${model.name}${model.state === "here" ? "" : `, ${size(model.size)} to download`}. No account, no key.` : "No account, no key."}
            on={speech === "local"}
            choose={bySpeech("local")}
          >
            {model && (
              <div className="fields">
                <Pick
                  label="Model"
                  value={model.id}
                  onChange={setOther}
                  options={local.models
                    .filter((m) => m.kind === "speech")
                    .map((m) => ({ value: m.id, label: m.name, note: `${m === best ? "Recommended here. " : ""}${localNote(m.id) ?? m.by}. ${m.state === "here" ? "Here already" : size(m.size)}` }))}
                />
              </div>
            )}
          </Way>
          {keys<Speech>(["openrouter", "groq", "openai", "mistral", "custom"], speech, bySpeech)}
        </div>
      ),
      go: speech === "local" && model && model.state === "missing" ? "Download and go on" : "Go on",
      act: speechDone,
      ready: setUp(speech),
      later: true,
    },
    text: {
      title: "Who should write?",
      lead: "Cleaning up what you say, changing texts and summing up meetings is a job for a language model.",
      body: (
        <div className="card" role="radiogroup" aria-label="Who should write?">
          <Way name="My ChatGPT plan" hint="With the usage that is included in it, at no extra cost." on={writer === "chatgpt"} choose={byWriter("chatgpt")}>
            <div className="fields">
              {signedIn ? (
                <span className="fine">
                  <Tick />
                  Signed in{chatgpt?.email && ` as ${chatgpt.email}`}
                </span>
              ) : (
                <ContinueWithChatGpt />
              )}
            </div>
          </Way>
          {/* These two are here for whoever has their key already. */}
          {keys<Writer>([...(["groq", "mistral"] as const).filter((id) => id === speech || id === writer), "openrouter", "anthropic", "openai", "gemini", "custom"], writer, byWriter, WRITES)}
          <Way name="Nobody for now" hint="You get exactly what was heard, and meetings are written down but not summed up. You can change that at any time." on={writer === "nobody"} choose={byWriter("nobody")} />
        </div>
      ),
      go: "Go on",
      act: textDone,
      ready: setUp(writer),
      later: !setUp(writer) || !!problem,
    },
    microphone: { title: "Say something", lead: "OpenDictate only listens while you dictate or record.", body: <Meter auto />, go: "Go on" },
    typing: {
      title: "Let OpenDictate type for you",
      lead: isMac
        ? "To put your words into other apps, to read the text you select, and to use a single key such as Right ⌘, OpenDictate has to be allowed in System Settings under Privacy & Security, Accessibility."
        : "To put your words into other apps, OpenDictate acts as a keyboard. To use a single key such as Right Ctrl, it has to read yours. You will be asked for your password once.",
      body: typing ? (
        <p className="fine">
          <Tick />
          Allowed. Everything is ready.
        </p>
      ) : (
        <p className="control">
          <Button primary busy={granting} onClick={allow}>
            Allow…
          </Button>
          {isMac && <Button onClick={() => api.openPrivacySettings("accessibility")}>Open System Settings</Button>}
        </p>
      ),
      go: typing ? "Go on" : "Not now",
    },
    try: {
      title: coming ? "Nearly there" : "Try it",
      lead: coming ? (
        coming.state === "missing" ? (
          <>
            {coming.name} isn’t here yet. {coming.problem} <Link onClick={() => api.localFetch(coming.id, ["dictation", "meetings"])}>Try again</Link>
          </>
        ) : (
          `${coming.name} is ${coming.state === "trying" ? "being tried out" : "on its way"}. You can close this and go on with something else: it is downloaded all the same.`
        )
      ) : (
        <HowTo />
      ),
      body: (
        <>
          {coming && coming.state !== "missing" && (
            <p className="coming">
              <Load model={coming} />
              {coming.state === "trying" ? "Trying it out" : `${size(coming.done)} of ${size(coming.size)}`}
            </p>
          )}
          {!coming && <Area autoFocus minRows={5} value={text} placeholder="Your words appear here." aria-label="Try it here" onChange={(e) => setText(e.target.value)} />}
          <p className="hint">
            {tried ? "That’s it. " : ""}OpenDictate stays in the {trayName} when you close this window, and the shortcut works everywhere. Meetings are recorded from there, or with the button at the
            bottom left.
          </p>
        </>
      ),
      go: "Done",
    },
  };
  const p = page[step];
  const act = p.act ?? next;
  const can = p.ready !== false && !checking;

  /** What has come out of the steps. */
  const result = (s: Step): string => {
    switch (s) {
      case "speech":
        return coming ? `${coming.name}, ${coming.state === "coming" ? percent(coming) : coming.state === "trying" ? "nearly there" : "not here yet"}` : usable(stt) ? (awaited?.name ?? KEYS[stt.provider as "openrouter"]?.name ?? "") : "Not set up";
      case "text":
        return !settings.meetings.llm.provider ? "Nobody for now" : !usable(settings.meetings.llm) ? "Not set up" : settings.meetings.llm.provider === "chatgpt" ? "ChatGPT" : (KEYS[settings.meetings.llm.provider as "openrouter"]?.name ?? "");
      case "microphone":
        return env?.microphone === "granted" || !isMac ? "Allowed" : "Not allowed yet";
      case "typing":
        return typing ? "Allowed" : "Not allowed yet";
      default:
        return "";
    }
  };

  // Return does what the button does.
  const enter = useRef(act);
  enter.current = act;
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!isEnter(e) || e.shiftKey || !can) return;
      if ((e.target as HTMLElement).closest("textarea, button, .menu, dialog")) return;
      e.preventDefault();
      enter.current();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [can]);

  return (
    <>
      <Welcome />
      <div className="side" data-view="welcome">
        <div className="bar" data-tauri-drag-region>
          {!isMac && (
            <span className="brand" data-tauri-drag-region>
              <Logo />
              OpenDictate
            </span>
          )}
        </div>
        <nav className="list" aria-label="Steps">
          {steps.map((s, i) => (
            <button key={s} type="button" className={cx("row", i > at && "ahead")} disabled={i > at} aria-current={i === at ? "step" : undefined} onClick={() => show(s)}>
              <b>{NAMES[s]}</b>
              {i < at && result(s) && <span className="sub">{result(s)}</span>}
            </button>
          ))}
        </nav>
      </div>
      <Page key={step} view="welcome" top={<b className="small">{NAMES[step]}</b>}>
        <article className="doc narrow settings welcome">
          <header>
            <h1>{p.title}</h1>
          </header>
          <div className="lead">{p.lead}</div>
          {p.body}
          <div className="go-on">
            <Button primary={step !== "typing" || typing} busy={checking} disabled={!can} onClick={act}>
              {checking ? "Checking…" : p.go}
            </Button>
            {p.later && <Button onClick={next}>Later</Button>}
          </div>
        </article>
      </Page>
    </>
  );
}

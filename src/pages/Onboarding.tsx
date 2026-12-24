import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ContinueWithChatGpt, Welcome } from "../components/ChatGpt";
import { Wave } from "../components/Wave";
import { Area, Button, Choice, Entry, Link, Secret, Text, cx, useSay } from "../components/ui";
import { WindowButtons } from "../components/WindowButtons";
import { api, errorText, useEvent, type ModelRef, type ProviderId } from "../lib/api";
import { firstModel } from "../lib/catalog";
import { isEnter } from "../lib/keys";
import { useChatGpt } from "../lib/live";
import { computer, isMac, trayName } from "../lib/platform";
import { useStore } from "../lib/store";
import { HowTo } from "./Dictations";

type Step = "start" | "speech" | "text" | "microphone" | "typing" | "try";

const NAMES: Record<Step, string> = { start: "Welcome", speech: "Speech", text: "Text", microphone: "Microphone", typing: "Typing", try: "Try it" };

const SPEECH: { value: ProviderId; label: string; hint: string }[] = [
  { value: "openrouter", label: "OpenRouter", hint: "One key for nearly all models. An hour of meetings costs about ten cents" },
  { value: "groq", label: "Groq", hint: "Very quick, with a free allowance, but doesn’t tell voices apart" },
  { value: "openai", label: "OpenAI", hint: "With a key from platform.openai.com" },
  { value: "mistral", label: "Mistral", hint: "Voxtral, from Europe" },
  { value: "custom", label: "My own server", hint: "Anything that speaks OpenAI’s protocol" },
];

export function Onboarding({ onDone }: { onDone: () => void }) {
  const { settings, update, providers, system, refreshSystem } = useStore();
  const chatgpt = useChatGpt();
  const say = useSay();
  const env = system?.environment;
  // Once shown, the step stays: granting the permission must not make it vanish.
  const needsTyping = useRef(false);
  if (isMac && env && !env.accessibility) needsTyping.current = true;
  if (env?.os === "linux" && (!env.uinput_access || !env.input_access)) needsTyping.current = true;
  const steps = (["start", "speech", "text", "microphone", "typing", "try"] as Step[]).filter((s) => s !== "typing" || needsTyping.current);
  const [step, setStep] = useState<Step>("start");
  const at = steps.indexOf(step);
  const next = () => (at === steps.length - 1 ? onDone() : setStep(steps[at + 1]));

  // Speech: a provider and its key.
  const [provider, setProvider] = useState<ProviderId>(settings.dictation.stt.provider);
  const info = providers.find((p) => p.id === provider);
  const own = settings.providers[provider];
  const [checking, setChecking] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const connect = async () => {
    setChecking(true);
    setProblem(null);
    try {
      await api.testProvider(provider, own.api_key, own.base_url);
      const list = provider === "groq" || provider === "custom" ? await api.listModels(provider, "llm").catch(() => []) : [];
      const good = [/gpt-oss-120b/, /llama-3\.3-70b/, /gpt-oss/, /llama|qwen|mistral|gemma|kimi/];
      const some = good.map((g) => list.find((m) => g.test(m.id))).find(Boolean)?.id ?? list[0]?.id;
      update((s) => {
        s.dictation.stt = { provider, model: firstModel("dictation", provider) };
        s.meetings.stt = { provider, model: firstModel("meeting_speech", provider) };
        // Texts, too, unless the user's ChatGPT plan takes care of them.
        const quick = firstModel("command", provider) || some;
        const thorough = firstModel("meeting_text", provider) || some;
        const free = (now: ModelRef) => !(signedIn && now.provider === "chatgpt");
        if (quick && free(s.dictation.polish_model)) s.dictation.polish_model = { provider, model: quick };
        if (quick && free(s.command.llm)) s.command.llm = { provider, model: quick };
        if (thorough && free(s.meetings.llm)) s.meetings.llm = { provider, model: thorough };
      });
      next();
    } catch (e) {
      setProblem(errorText(e));
    } finally {
      setChecking(false);
    }
  };

  // The microphone: on macOS the first look shows the system's question.
  const [listening, setListening] = useState<boolean | "over">(false);
  const [deaf, setDeaf] = useState<string | null>(null);
  const [turn, setTurn] = useState(0);
  const allowed = isMac ? env?.microphone : "granted";
  // After a minute it ends by itself.
  useEvent("od://mic-test-over", () => setListening("over"));
  useEffect(() => {
    if (step !== "microphone") return;
    setDeaf(null);
    api.micTest(true).then(
      () => setListening(true),
      (e) => setDeaf(errorText(e)),
    );
    return () => {
      setListening(false);
      api.micTest(false).catch(() => {});
    };
  }, [step, allowed, turn]);
  useEffect(() => {
    if ((step !== "microphone" || allowed === "granted") && step !== "typing") return;
    const id = window.setInterval(refreshSystem, 1000);
    return () => window.clearInterval(id);
  }, [step, allowed, refreshSystem]);

  const [granting, setGranting] = useState(false);
  const [tried, setTried] = useState(false);
  const [text, setText] = useState("");
  useEvent("od://history", () => step === "try" && setTried(true));

  const ready = info ? (info.needs_key ? own.api_key.trim() : own.base_url.trim()) : "";
  const signedIn = chatgpt?.access === "ready";
  const typing = isMac ? !!env?.accessibility : !!env?.uinput_access;

  const page: Record<Step, { title: string; body: ReactNode; go?: ReactNode; skip?: boolean }> = {
    start: {
      title: "OpenDictate writes down what is said",
      body: (
        <>
          <p>What you say, typed into any app. What you want done with a text, spoken instead of typed. And meetings: who said what, what was decided, and who does what by when.</p>
          <p className="mt-3">It works with AI models of your choice. Setting them up takes about two minutes.</p>
        </>
      ),
      go: "Set it up",
    },
    speech: {
      title: "Who should turn speech into text?",
      body: (
        <>
          <p>You need a key from one of these providers. It is kept on this {computer} and only sent to that provider.</p>
          <div className="mt-4 text-base">
            <Choice
              value={provider}
              onChange={(v) => {
                setProvider(v);
                setProblem(null);
              }}
              options={SPEECH}
            />
          </div>
          <div className="mt-4 flex max-w-[480px] flex-col gap-2 text-base">
            {provider === "custom" && (
              <Text className="font-mono text-small" aria-label="Address" value={own.base_url} placeholder={info?.base_url} onChange={(e) => update((s) => void (s.providers.custom.base_url = e.target.value))} />
            )}
            <div className="flex items-center gap-3">
              <Secret
                label="Key"
                value={own.api_key}
                placeholder={provider === "custom" ? "Key, if it needs one" : `Key${info?.key_hint ? `, ${info.key_hint}` : ""}`}
                onChange={(v) => {
                  setProblem(null);
                  update((s) => void (s.providers[provider].api_key = v));
                }}
              />
              {info?.key_url && (
                <Link className="shrink-0" onClick={() => openUrl(info.key_url)}>
                  Get a key
                </Link>
              )}
            </div>
            {problem && <p className="text-amber">{problem}</p>}
          </div>
        </>
      ),
      go: "Continue",
      skip: true,
    },
    text: {
      title: "Who should write?",
      body: (
        <>
          <p>
            Cleaning up what you say, changing texts and summing up meetings is a job for a language model. If you have a ChatGPT plan, OpenDictate can use the usage that is included in it, at no
            extra cost.
          </p>
          <div className="mt-5 text-base">
            {signedIn ? (
              <p>
                Signed in{chatgpt?.email && ` as ${chatgpt.email}`}. <span className="text-ink-2">You can change what it is used for under Settings, Models.</span>
              </p>
            ) : (
              <ContinueWithChatGpt />
            )}
          </div>
          {!signedIn && ready && <p className="mt-4 text-base text-ink-2">Or go on without: then {info?.name} does this, too.</p>}
        </>
      ),
      go: "Continue",
    },
    microphone: {
      title: "Say something",
      body: (
        <>
          <p>The line should move while you speak.</p>
          <div className="mt-5 flex h-10 items-center">
            {deaf ? (
              <p className="text-base text-amber">
                {deaf} {isMac && allowed !== "undetermined" && <Link onClick={() => api.openPrivacySettings("microphone")}>Open System Settings</Link>}
              </p>
            ) : listening === "over" ? (
              <Link className="text-base" onClick={() => setTurn(turn + 1)}>
                Listen again
              </Link>
            ) : (
              listening && <Wave event="od://mic-level" bars={60} height={36} />
            )}
          </div>
        </>
      ),
      go: "Continue",
    },
    typing: {
      title: "Let OpenDictate type for you",
      body: isMac ? (
        <>
          <p>
            To put your words into other apps, to read the text you select, and to use a single key such as Right ⌘, OpenDictate has to be allowed in System Settings under Privacy & Security,
            Accessibility.
          </p>
          <div className="mt-5 flex items-center gap-4 text-base">
            {typing ? (
              <p>Allowed. Everything is ready.</p>
            ) : (
              <>
                <Button primary onClick={() => api.requestPermission("accessibility").catch((e) => say(errorText(e), true))}>
                  Allow…
                </Button>
                <Link onClick={() => api.openPrivacySettings("accessibility")}>Open System Settings</Link>
              </>
            )}
          </div>
        </>
      ) : (
        <>
          <p>To put your words into other apps, OpenDictate acts as a keyboard. To use a single key such as Right Ctrl, it has to read yours. You will be asked for your password once.</p>
          <div className="mt-5 text-base">
            {typing && env?.input_access ? (
              <p>Allowed. Everything is ready.</p>
            ) : (
              <Button
                primary
                busy={granting}
                onClick={async () => {
                  setGranting(true);
                  try {
                    say(await api.fixPermissions(true));
                    await refreshSystem();
                  } catch (e) {
                    say(errorText(e), true);
                  } finally {
                    setGranting(false);
                  }
                }}
              >
                Allow…
              </Button>
            )}
          </div>
        </>
      ),
      go: typing ? "Continue" : "Not now",
    },
    try: {
      title: "Try it",
      body: (
        <>
          <HowTo />
          <div className="mt-4">
            <Area autoFocus minRows={5} className="text-read" value={text} placeholder="Your words appear here." aria-label="Try it here" onChange={(e) => setText(e.target.value)} />
          </div>
          <p className="mt-3 text-base text-ink-2">
            {tried ? "That’s it. " : ""}
            {isMac ? "OpenDictate stays in the menu bar when you close this window" : `OpenDictate stays in the ${trayName} when you close this window`}, and the shortcut works everywhere. Meetings are recorded from
            there, or from the button at the top right.
          </p>
        </>
      ),
      go: "Done",
    },
  };
  const p = page[step];

  // Return does what the button does.
  const act = step === "speech" ? connect : next;
  const enter = useRef(act);
  enter.current = act;
  const can = step !== "speech" || (!!ready && !checking);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!isEnter(e) || e.shiftKey || !can) return;
      if ((e.target as HTMLElement).closest("textarea, button")) return;
      e.preventDefault();
      enter.current();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [can]);

  return (
    <div className="frame">
      <Welcome />
      <header data-tauri-drag-region className="flex h-[52px] shrink-0 items-center justify-end pr-2">
        {!isMac && <WindowButtons />}
      </header>
      <main className="min-h-0 flex-1 overflow-y-auto pb-10">
        <Entry
          className="pt-[10vh]"
          aside={
            <ol className="flex flex-col gap-1.5 pt-[5px]">
              {steps.map((s, i) => (
                <li key={s}>
                  <button type="button" disabled={i >= at} aria-current={i === at ? "step" : undefined} className={cx(i === at ? "font-medium" : i < at ? "text-ink-2 hover:text-ink" : "text-ink-3")} onClick={() => setStep(s)}>
                    {NAMES[s]}
                  </button>
                </li>
              ))}
            </ol>
          }
        >
          <h1 className="text-title font-semibold">{p.title}</h1>
          <div className="mt-3 max-w-[60ch] text-read">{p.body}</div>
          <div className="mt-8 flex items-center gap-4">
            <Button primary={step !== "typing" || typing} busy={checking} disabled={!can} onClick={act}>
              {checking ? "Checking…" : p.go}
            </Button>
            {p.skip && <Link onClick={next}>Later</Link>}
          </div>
        </Entry>
      </main>
    </div>
  );
}

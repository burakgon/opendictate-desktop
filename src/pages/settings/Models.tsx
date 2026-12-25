import { openUrl } from "@tauri-apps/plugin-opener";
import { useState, type ReactNode } from "react";
import { ContinueWithChatGpt, InBrowser, letChatGpt, USAGE_URL, UsingPlan, useSignIn } from "../../components/ChatGpt";
import { Close, More, Tick } from "../../components/icons";
import { ModelPicker, percent, Thinking, thinks, useChoose, useModelName, useProviderName } from "../../components/ModelPicker";
import { Button, IconButton, Link, MenuItem, MenuLine, Popover, Secret, Text, useSay } from "../../components/ui";
import { api, errorText, type Account, type LocalModel, type LocalTask, type ModelRef, type ProviderInfo, type Reasoning, type Settings } from "../../lib/api";
import { fitModels, localNote, recommended, size, type Job } from "../../lib/catalog";
import { count } from "../../lib/format";
import { useChatGpt, useLocal } from "../../lib/live";
import { computer } from "../../lib/platform";
import { useStore, useUsable } from "../../lib/store";
import { writeWith, writing } from "../../lib/writers";
import type { PageOf, World } from "./parts";

const ABOUT: Record<Account, string> = {
  chatgpt: "Cleaning up, commands and summaries run on your plan, without an API key.",
  openrouter: "One key for nearly all models, for speech and for text.",
  openai: "Speech and text. Billed separately from a ChatGPT subscription.",
  groq: "Very quick Whisper for speech, and open models for text.",
  mistral: "Speech and text.",
  gemini: "Text.",
  anthropic: "Text.",
  custom: "One in your network, or on this computer: Ollama, LM Studio, vLLM, LocalAI, speaches, whisper.cpp.",
};

/** The jobs, and which model does each. */
const JOBS: { job: Job; name: string; of: (s: Settings) => ModelRef }[] = [
  { job: "dictation", name: "Dictation", of: (s) => s.dictation.stt },
  { job: "meeting_speech", name: "Meetings", of: (s) => s.meetings.stt },
  { job: "polish", name: "Clean-up", of: (s) => s.dictation.polish_model },
  { job: "command", name: "Commands", of: (s) => s.command.llm },
  { job: "meeting_text", name: "Summaries", of: (s) => s.meetings.llm },
];
/** "Dictation, meetings and summaries" */
function listed(names: string[]): string {
  const all = names.map((n, i) => (i ? n.toLowerCase() : n));
  return all.length > 1 ? `${all.slice(0, -1).join(", ")} and ${all[all.length - 1]}` : (all[0] ?? "");
}

// ---------------------------------------------------------------------------------------------
// Accounts
// ---------------------------------------------------------------------------------------------

function Accounts() {
  const { providers, settings } = useStore();
  const usable = useUsable();
  const chatgpt = useChatGpt();
  const name = useProviderName();
  // Chosen from the menu, and not filled in yet.
  const [opened, setOpened] = useState<string[]>([]);
  const all = providers.filter((p): p is ProviderInfo & { id: Account } => p.id !== "local");
  const there = ({ id }: ProviderInfo) =>
    opened.includes(id) || JOBS.some((j) => j.of(settings).provider === id) || (id === "chatgpt" ? !!chatgpt && (chatgpt.access !== "signed_out" || chatgpt.signing_in || chatgpt.unsaved) : usable({ provider: id }));
  const rest = all.filter((p) => !there(p));
  return (
    <div className="accounts">
      {all.filter(there).map((p) => (p.id === "chatgpt" ? <ChatGptAccount key={p.id} /> : <KeyAccount key={p.id} info={p} isNew={opened.includes(p.id)} onRemoved={() => setOpened((l) => l.filter((x) => x !== p.id))} />))}
      {rest.length > 0 && (
        <div className="set">
          <Popover
            button={(props) => (
              <Button aria-haspopup="menu" {...props}>
                Connect another…
              </Button>
            )}
          >
            {(close) =>
              rest.map((p) => (
                <MenuItem
                  key={p.id}
                  note={ABOUT[p.id]}
                  onClick={() => {
                    close();
                    setOpened((l) => [...l, p.id]);
                  }}
                >
                  {name(p.id)}
                </MenuItem>
              ))
            }
          </Popover>
        </div>
      )}
    </div>
  );
}

function NotSaved({ signedIn }: { signedIn?: boolean }) {
  return (
    <p className="rec">
      This could not be saved; the disk may be full. OpenDictate keeps trying. {signedIn ? "If you quit before it succeeds, you have to sign in again." : "Wait until this message is gone before you quit."}
    </p>
  );
}

function ChatGptAccount() {
  const { signIn, status } = useSignIn();
  const { settings, update } = useStore();
  const say = useSay();
  if (!status) return null;
  const ready = status.access === "ready";
  const texts = JOBS.slice(2).filter((j) => j.of(settings).provider === "chatgpt").length;
  const more = (
    <Popover
      align="end"
      button={(props) => (
        <IconButton className="less" aria-haspopup="menu" label="More" {...props}>
          <More />
        </IconButton>
      )}
    >
      {(close) => {
        const item = (f: () => unknown) => () => {
          close();
          f();
        };
        return (
          <>
            {ready && <MenuItem onClick={item(() => openUrl(USAGE_URL))}>Manage usage…</MenuItem>}
            {status.known && (
              <>
                {ready && <MenuLine />}
                {status.others.map((o) => (
                  <MenuItem key={o.id} onClick={item(() => signIn(o.id))}>
                    {o.email || "Another account, without an address"}
                  </MenuItem>
                ))}
                <MenuItem onClick={item(() => signIn("new"))}>Another account…</MenuItem>
              </>
            )}
            {ready && (
              <>
                <MenuLine />
                <MenuItem onClick={item(async () => say((await api.chatgptSignOut()) ? "Signed out" : "Signed out here. OpenAI could not be reached to confirm it."))}>Sign out</MenuItem>
              </>
            )}
          </>
        );
      }}
    </Popover>
  );
  return (
    <div className="set">
      <div>
        <b>ChatGPT</b>
        <p>
          {ready
            ? `Signed in${status.email ? ` as ${status.email}` : ""}. For cleaning up, commands and summaries.`
            : status.access === "plan_off"
              ? "You are signed in, but OpenDictate may not use your plan. Sign in again and allow it."
              : ABOUT.chatgpt}
        </p>
        {status.unsaved && <NotSaved signedIn={ready} />}
      </div>
      <div className="control">
        {!ready ? <ContinueWithChatGpt /> : status.signing_in ? <InBrowser /> : texts < 3 && <Button onClick={() => update(letChatGpt())}>Use it for all texts</Button>}
        {(ready || status.known) && !status.signing_in && more}
      </div>
    </div>
  );
}

function KeyAccount({ info, isNew, onRemoved }: { info: ProviderInfo & { id: Account }; isNew: boolean; onRemoved: () => void }) {
  const { settings, update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const name = useProviderName()(info.id);
  const own = settings.providers[info.id];
  const [state, setState] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const custom = info.id === "custom";
  const there = usable({ provider: info.id });
  const { id } = info;

  const check = async () => {
    setBusy(true);
    setState(null);
    try {
      await api.testProvider(info.id, own.api_key, own.base_url);
      setState({ ok: true, text: "It works" });
      // Whatever had nobody to do it is done from now on.
      update((s) => fitModels(s, usable, local));
    } catch (e) {
      setState({ ok: false, text: errorText(e) });
    } finally {
      setBusy(false);
    }
  };
  const remove = async () => {
    const jobs = JOBS.filter((j) => j.of(settings).provider === info.id).map((j) => j.name);
    if (there && jobs.length && !(await api.confirm(`Remove ${custom ? "your server" : `the key for ${name}`}?`, `${listed(jobs)} will need another model.`, "Remove"))) return;
    update((s) => void (s.providers[info.id] = { api_key: "", base_url: "" }));
    setState(null);
    onRemoved();
  };
  const change = (field: "api_key" | "base_url") => (value: string) => {
    setState(null);
    update((s) => void (s.providers[info.id][field] = value));
  };
  return (
    <div className="set">
      <div>
        <b>{name}</b>
        <p>
          {ABOUT[info.id]} {info.key_url && !there && <Link onClick={() => openUrl(info.key_url)}>Get a key</Link>}
        </p>
        {state && !state.ok && <p className="rec">{state.text}</p>}
      </div>
      <div className="control">
        {custom && <Text aria-label="Address" value={own.base_url} placeholder={info.base_url} onChange={(e) => change("base_url")(e.target.value)} />}
        <Secret label={`Key for ${name}`} autoFocus={isNew && !custom} value={own.api_key} placeholder={custom ? "Key, if it needs one" : info.key_hint ? `Paste the key, ${info.key_hint}` : "Paste the key"} onChange={change("api_key")} />
        {state?.ok && id !== "chatgpt" && info.llm && writing(settings).some((m) => !m.provider) && <Button onClick={() => writeWith(id).then(update)}>Use it for all texts</Button>}
        {state?.ok ? (
          <span className="fine">
            <Tick />
            {state.text}
          </span>
        ) : (
          <Button disabled={!there} busy={busy} onClick={check}>
            Check
          </Button>
        )}
        <IconButton className="less" label="Remove" onClick={remove}>
          <Close />
        </IconButton>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------
// Models on this computer
// ---------------------------------------------------------------------------------------------

function OnThisComputer() {
  const local = useLocal();
  const { settings } = useStore();
  const usable = useUsable();
  const { stt: forMeetings } = settings.meetings;
  // Whoever has meetings written down here also needs the model that tells the voices apart.
  const used = (m: LocalModel) => (m.kind === "voices" ? forMeetings.provider === "local" : [settings.dictation.stt, forMeetings].some((r) => r.provider === "local" && r.model === m.id));
  const mine = local.models.filter((m) => m.state !== "missing" || m.problem || used(m));
  const best = recommended(local, settings.dictation.language);
  const rest = local.models.filter((m) => m.kind === "speech" && !mine.includes(m)).sort((a, b) => Number(b === best) - Number(a === best));
  const fetch = (id: string) => {
    // It takes over what nobody can do, now or as soon as another one is here. For the rest there
    // is a button.
    const idle = (r: ModelRef, task: LocalTask) => !usable(r) && !local.models.some((m) => (m.state === "coming" || m.state === "trying") && (m.tasks.includes(task) || (r.provider === "local" && r.model === m.id)));
    const tasks: LocalTask[] = [];
    if (idle(settings.dictation.stt, "dictation")) tasks.push("dictation");
    if (idle(settings.meetings.stt, "meetings")) tasks.push("meetings");
    api.localFetch(id, tasks).catch(console.error);
  };
  return (
    <div className="accounts">
      {mine.map((m) => (
        <LocalRow key={m.id} model={m} />
      ))}
      {rest.length > 0 && (
        <div className="set">
          <Popover
            button={(props) => (
              <Button aria-haspopup="menu" {...props}>
                Download a model…
              </Button>
            )}
          >
            {(close) =>
              rest.map((m) => (
                <MenuItem
                  key={m.id}
                  note={`${m === best && !mine.some((x) => x.kind === "speech") ? "Recommended here. " : ""}${localNote(m.id) ?? m.by}. ${count(m.languages.length, "language")}, ${size(m.size)}`}
                  onClick={() => {
                    close();
                    fetch(m.id);
                  }}
                >
                  {m.name}
                </MenuItem>
              ))
            }
          </Popover>
        </div>
      )}
    </div>
  );
}

/** How far a download is. */
export const Load = ({ model: m }: { model: LocalModel }) => (
  <span className="load" role="progressbar" aria-label={m.name} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.floor((m.done / m.size) * 100)}>
    <i style={{ width: `${(m.done / m.size) * 100}%` }} />
  </span>
);

function LocalRow({ model: m }: { model: LocalModel }) {
  const { settings } = useStore();
  const choose = useChoose();
  const say = useSay();
  const jobs = JOBS.slice(0, 2).filter((j) => j.of(settings).provider === "local" && j.of(settings).model === m.id);
  const rest = JOBS.slice(0, 2).filter((j) => !jobs.includes(j));
  const speech = m.kind === "speech";
  const use = (list: typeof JOBS) => list.forEach((j) => choose(j.job, { provider: "local", model: m.id }));

  const about = (): ReactNode => {
    if (m.state === "coming")
      return (
        <>
          {size(m.done)} of {size(m.size)}
        </>
      );
    if (m.state === "trying") return "Being tried out. The first time that takes a moment.";
    if (m.problem) return <span className="rec">{m.problem}</span>;
    if (!speech) return `Tells the voices in meetings apart. ${m.state === "missing" ? `Not on this ${computer} yet, ` : ""}${size(m.size)}`;
    if (m.state === "missing") return `Not on this ${computer} yet. ${size(m.size)}`;
    // Nobody waits longer than that for a sentence.
    const slow = m.secs !== null && m.secs > 3 ? `. Slow here: a sentence takes ${m.secs.toFixed(0)} seconds.` : "";
    return `${localNote(m.id) ?? m.by}. ${count(m.languages.length, "language")}, ${size(m.size)}${slow}`;
  };
  const remove = async () => {
    const left = speech
      ? jobs.length
        ? `${listed(jobs.map((j) => j.name))} will need another model.`
        : "It can be downloaded again."
      : settings.meetings.stt.provider === "local"
        ? "Without it, the voices in meetings can’t be told apart."
        : "It can be downloaded again.";
    if (await api.confirm(`Delete ${m.name}?`, left, "Delete")) api.localDelete(m.id).catch((e) => say(errorText(e), true));
  };
  return (
    <div className="set">
      <div>
        <b>{m.name}</b>
        <p>{about()}</p>
      </div>
      <div className="control">
        {m.state === "coming" && (
          <>
            <Load model={m} />
            <Button onClick={() => api.localStop(m.id)}>Stop</Button>
          </>
        )}
        {m.state === "missing" && <Button onClick={() => api.localFetch(m.id, [])}>{m.problem ? "Try again" : m.done > 0 ? "Go on" : "Download"}</Button>}
        {m.state === "here" && speech && rest.length > 0 && <Button onClick={() => use(rest)}>{jobs.length ? `Use it for ${rest[0].name.toLowerCase()}, too` : "Use it for all speech"}</Button>}
        {m.state === "here" && speech && !rest.length && (
          <span className="fine">
            <Tick />
            In use
          </span>
        )}
        {(m.state === "here" || (m.state === "missing" && m.done > 0)) && (
          <Popover
            align="end"
            button={(props) => (
              <IconButton className="less" aria-haspopup="menu" label="More" {...props}>
                <More />
              </IconButton>
            )}
          >
            {(close) => (
              <>
                {m.state === "here" &&
                  speech &&
                  rest.map((j) => (
                    <MenuItem
                      key={j.job}
                      onClick={() => {
                        close();
                        use([j]);
                      }}
                    >
                      Use it for {j.name.toLowerCase()}
                    </MenuItem>
                  ))}
                {m.state === "here" && speech && rest.length > 0 && <MenuLine />}
                <MenuItem
                  note={`By ${m.by}, ${m.licence}`}
                  onClick={() => {
                    close();
                    remove();
                  }}
                >
                  Delete…
                </MenuItem>
              </>
            )}
          </Popover>
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------
// Who does what
// ---------------------------------------------------------------------------------------------

/** Below a job: what it is, or what is missing. */
function About({ job, children }: { job: Job; children: string }) {
  const { settings } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const provider = useProviderName();
  const nameOf = useModelName();
  const { signIn, status } = useSignIn();
  const value = JOBS.find((j) => j.job === job)!.of(settings);
  const works = usable(value);
  const task: LocalTask | null = job === "dictation" ? "dictation" : job === "meeting_speech" ? "meetings" : null;
  const coming = local.models.find((m) => m.kind === "speech" && ((task && m.tasks.includes(task)) || (value.provider === "local" && value.model === m.id)) && (m.state === "coming" || m.state === "trying"));

  if (coming) {
    const how = coming.state === "trying" ? "is being tried out" : `is on its way, ${percent(coming)}`;
    return `${coming.name} ${how}. ${works ? `Until then ${nameOf(job, value)} goes on.` : "Until then nothing is written down."}`;
  }
  if (works) {
    const voices = local.models.find((m) => m.kind === "voices");
    if (job === "meeting_speech" && value.provider === "local" && voices && voices.state !== "here")
      return voices.state === "missing" ? "The model that tells voices apart is missing: download it above." : `The model that tells voices apart is on its way, ${percent(voices)}.`;
    return value.provider === "chatgpt" ? (
      <>
        {children} <UsingPlan />
      </>
    ) : (
      children
    );
  }
  if (!value.provider)
    return job === "polish" ? "Nobody does that: what you say is typed as it was heard." : job === "command" ? "Nobody does that. With a model, you can change and write texts by voice." : "Meetings are written down, but not summed up.";
  if (value.provider === "local") return <span className="rec">{nameOf(job, value)} isn’t on this {computer}. Download it above, or choose another one.</span>;
  if (value.provider === "chatgpt")
    return (
      <>
        <span className="rec">{status?.access === "plan_off" ? "OpenDictate may not use your plan yet." : "You are not signed in."}</span> <Link onClick={() => signIn()}>Continue with ChatGPT</Link>
      </>
    );
  return <span className="rec">{value.provider === "custom" ? "The address of your server is missing." : `There is no key for ${provider(value.provider)} yet.`}</span>;
}

/** A model, and right beside it how much it thinks before it answers. */
function TextModel({ job, label, level }: { job: Job; label: string; level: (s: Settings, v?: Reasoning) => Reasoning }) {
  const { settings, update } = useStore();
  const value = JOBS.find((j) => j.job === job)!.of(settings);
  const model = <ModelPicker job={job} value={value} label={`Model for ${label}`} />;
  if (!thinks(value)) return model;
  return (
    <span className="duo">
      {model}
      <Thinking label={`Thinking for ${label}`} value={level(settings)} onChange={(v) => update((s) => void level(s, v))} />
    </span>
  );
}

const connected = (w: World) => {
  const names: [string, boolean][] = [
    [`This ${computer}`, w.usable({ provider: "local" })],
    ["ChatGPT", w.usable({ provider: "chatgpt" })],
    ["OpenRouter", w.usable({ provider: "openrouter" })],
    ["OpenAI", w.usable({ provider: "openai" })],
    ["Groq", w.usable({ provider: "groq" })],
    ["Mistral", w.usable({ provider: "mistral" })],
    ["Gemini", w.usable({ provider: "gemini" })],
    ["Anthropic", w.usable({ provider: "anthropic" })],
    ["Own server", w.usable({ provider: "custom" })],
  ];
  return names.filter((n) => n[1]).map((n) => n[0]);
};

export const Models: PageOf = {
  tab: "models",
  name: "Models",
  state: (w) => connected(w).join(", ") || "Nothing is set up yet",
  cards: [
    {
      title: `On this ${computer}`,
      hint: `Speech to text without an account and without the internet. What you say never leaves this ${computer}.`,
      rows: { local: { title: `Models on this ${computer}`, below: () => <OnThisComputer />, words: "local offline private download whisper parakeet cohere privacy" } },
    },
    {
      title: "Accounts",
      hint: `Keys stay on this ${computer} and are only sent to the provider they belong to.`,
      rows: { accounts: { title: "Accounts", below: () => <Accounts />, words: "account api key provider chatgpt openrouter openai groq mistral gemini anthropic own server local ollama sign in" } },
    },
    {
      title: "Speech to text",
      rows: {
        m_dictation: {
          name: "Dictation",
          hint: <About job="dictation">Turns what you say into text.</About>,
          control: ({ settings: s }) => <ModelPicker job="dictation" value={s.dictation.stt} label="Model for dictation" />,
          words: "model speech to text whisper",
        },
        m_meetings: {
          name: "Meetings",
          hint: <About job="meeting_speech">Writes down what was said, and tells the voices apart.</About>,
          control: ({ settings: s }) => <ModelPicker job="meeting_speech" value={s.meetings.stt} label="Model for meetings" />,
          words: "model speech to text diarize speakers",
        },
      },
    },
    {
      title: "Text",
      hint: "Beside each model: how much it thinks before it answers. More helps with tricky texts, but takes longer.",
      rows: {
        m_clean: {
          name: "Clean-up",
          hint: ({ settings: s }) =>
            !s.dictation.polish ? (
              "Turned off under Dictation."
            ) : (
              <About job="polish">{thinks(s.dictation.polish_model) && ["low", "medium", "high"].includes(s.dictation.polish_reasoning) ? "Every dictation waits until it has thought." : "Punctuation, false starts and “um”s."}</About>
            ),
          control: () => <TextModel job="polish" label="the clean-up" level={(s, v) => (s.dictation.polish_reasoning = v ?? s.dictation.polish_reasoning)} />,
          words: "model polish llm thinking reasoning effort",
        },
        m_command: {
          name: "Commands",
          hint: <About job="command">Changes and writes texts by voice.</About>,
          control: () => <TextModel job="command" label="commands" level={(s, v) => (s.command.reasoning = v ?? s.command.reasoning)} />,
          words: "model llm thinking reasoning effort",
        },
        m_summary: {
          name: "Summaries",
          hint: <About job="meeting_text">And answers to questions about a meeting.</About>,
          control: () => <TextModel job="meeting_text" label="summaries" level={(s, v) => (s.meetings.reasoning = v ?? s.meetings.reasoning)} />,
          words: "model llm record thinking reasoning effort",
        },
      },
    },
  ],
};

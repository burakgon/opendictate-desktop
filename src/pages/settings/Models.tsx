import { AnimatePresence, motion } from "motion/react";
import { useState, type ReactNode } from "react";
import { ContinueWithChatGpt, InBrowser, USAGE_URL, UsingPlan, useSignIn } from "../../components/ChatGpt";
import { Down, More, Tick, Trash } from "../../components/icons";
import { Logo } from "../../components/logos";
import { ModelPicker, percent, Thinking, thinks, useChoose, useModelName } from "../../components/ModelPicker";
import { full, Moon, upTo, writes } from "../../components/Moon";
import { AboutKey, KeyField, sends, useKey, Ways, type Way } from "../../components/Online";
import { Fits, Swap, Tells } from "../../components/parts";
import { Button, IconButton, Link, MenuItem, MenuLine, Popover } from "../../components/ui";
import { api, type Account, type LocalModel, type LocalTask, type ModelRef, type Reasoning, type Settings } from "../../lib/api";
import { doing, fitModels, localNote, recommended, size, SPEECH, TEXT, type Job } from "../../lib/catalog";
import { count } from "../../lib/format";
import { useLocal } from "../../lib/live";
import { quick, soft } from "../../lib/move";
import { computer } from "../../lib/platform";
import { failed, say } from "../../lib/say";
import { serviceOf, servicesFor, type Kind, type Service } from "../../lib/services";
import { useStore, useUsable } from "../../lib/store";
import { useGive } from "../../lib/writers";
import { useWorld, type PageOf, type World } from "./parts";

const NAMES: Record<Job, string> = { dictation: "Dictation", meeting_speech: "Meetings", polish: "Tidying up", command: "Commands", meeting_text: "Summaries" };
const jobsOf = (kind: Kind) => (kind === "speech" ? SPEECH : TEXT);
/** "Dictation, meetings and summaries" */
function listed(jobs: Job[]): string {
  const all = jobs.map((j, i) => (i ? NAMES[j].toLowerCase() : NAMES[j]));
  return all.length > 1 ? `${all.slice(0, -1).join(", ")} and ${all[all.length - 1]}` : (all[0] ?? "");
}
const nameOf = (id: string) => (id === "local" ? `this ${computer}` : id === "custom" ? "your own server" : (serviceOf(id)?.name ?? id));

/** What stands at the end of a row, and changes there. */
function Does({ is, children }: { is: string; children: ReactNode }) {
  return (
    <div className="does">
      <AnimatePresence mode="popLayout" initial={false}>
        <motion.span key={is} className="does" initial={{ opacity: 0, scale: 0.9 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.9, transition: { duration: 0.1 } }} transition={quick}>
          {children}
        </motion.span>
      </AnimatePresence>
    </div>
  );
}
const InUse = ({ text = "In use" }: { text?: string }) => (
  <span className="fine">
    <Tick size={15} /> {text}
  </span>
);
/** What unfolds below a row. What leaves doesn't hold the place open. */
const Under = ({ children }: { children: ReactNode }) => (
  <motion.div initial={{ opacity: 0, y: -6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, position: "absolute", inset: "0 0 auto", transition: { duration: 0.1 } }} transition={soft}>
    {children}
  </motion.div>
);

// ---------------------------------------------------------------------------------------------
// On this computer
// ---------------------------------------------------------------------------------------------

const onItsWay = (m: LocalModel) => m.state === "coming" || m.state === "trying";
const isLocal = (r: ModelRef, id?: string) => r.provider === "local" && (!id || r.model === id);

/** A model comes as a moon that fills. */
function Model({ m, best }: { m: LocalModel; best?: LocalModel }) {
  const { settings } = useStore();
  const local = useLocal();
  const choose = useChoose();
  const speech = m.kind === "speech";
  const [here, comes] = [m.state === "here", m.state === "coming"];
  const jobs = speech ? SPEECH.filter((j) => isLocal(doing(settings, j), m.id)) : isLocal(settings.meetings.stt) ? (["meeting_speech"] as Job[]) : [];
  const part = here ? 1 : m.done / m.size;

  const about = (): ReactNode => {
    if (comes) return `Downloading… ${percent(m)} of ${size(m.size)}`;
    if (m.state === "trying") return "Trying it out. The first time that takes a moment.";
    if (m.problem) return <span className="wrong">{m.problem}</span>;
    const knows = speech ? count(m.languages.length, "language") : "for meetings";
    if (!here && m.done > 0) return `${m.name} · ${percent(m)} of ${size(m.size)} is here`;
    // Nobody waits longer than that for a sentence.
    if (here && m.secs !== null && m.secs > 3) return `${m.name} · slow here: a sentence takes ${m.secs.toFixed(0)} seconds`;
    return `${m.name} · ${knows} · ${size(m.size)}`;
  };
  const fetch = () => {
    // It takes over what no other model on this computer does, or is about to do.
    const taken = (j: Job, task: LocalTask) => {
      const now = doing(settings, j);
      return (isLocal(now) && local.find(now.model)?.state === "here") || local.models.some((x) => x !== m && onItsWay(x) && x.tasks.includes(task));
    };
    const tasks: LocalTask[] = [];
    if (speech && !taken("dictation", "dictation")) tasks.push("dictation");
    if (speech && !taken("meeting_speech", "meetings")) tasks.push("meetings");
    api.localFetch(m.id, tasks).catch(failed);
  };
  const remove = async () => {
    const left = !jobs.length ? "It can be downloaded again." : speech ? `${listed(jobs)} will need another model.` : "Without it, the voices in meetings can’t be told apart.";
    if (await api.confirm(`Delete ${m.name}?`, left, "Delete")) api.localDelete(m.id).catch(failed);
  };
  const bin = (here || (m.state === "missing" && m.done > 0)) && (
    <Tells text={`Delete from this ${computer}`}>
      <IconButton label={`Delete ${m.name}`} onClick={remove}>
        <Trash />
      </IconButton>
    </Tells>
  );
  const all = !speech || jobs.length === SPEECH.length;
  return (
    <div className="set" title={`By ${m.by}, ${m.licence}`}>
      <div className="line-of">
        <Moon tile size={38} goal={here ? full() : m.state === "trying" ? writes() : upTo(part)} of={m.state === "trying" ? "trying" : part} live={m.state === "trying"} step={0} />
        <div className="says">
          <b>{speech ? localNote(m, best) : "Tells voices apart"}</b>
          <span className="p">{about()}</span>
        </div>
        <Does is={here ? (jobs.length ? `is${jobs.length}` : "here") : comes ? "comes" : m.state === "trying" ? "trying" : m.problem ? "wrong" : "no"}>
          {bin}
          {here && jobs.length > 0 && <InUse text={all ? "In use" : `For ${NAMES[jobs[0]].toLowerCase()}`} />}
          {here && speech && !all && <Button onClick={() => SPEECH.forEach((j) => choose(j, { provider: "local", model: m.id }))}>{jobs.length ? "Use for both" : "Use this"}</Button>}
          {comes && <Button onClick={() => api.localStop(m.id)}>Stop</Button>}
          {m.state === "missing" && <Button onClick={fetch}>{m.problem ? "Try again" : m.done > 0 ? "Go on" : "Download"}</Button>}
        </Does>
      </div>
    </div>
  );
}

function Here() {
  const local = useLocal();
  const { settings } = useStore();
  const [more, setMore] = useState(false);
  const best = recommended(local, settings.dictation.language);
  const all = local.models.filter((m) => m.kind === "speech").sort((a, b) => Number(b === best) - Number(a === best));
  const voices = local.models.filter((m) => m.kind === "voices" && (m.state !== "missing" || m.done > 0 || !!m.problem || isLocal(settings.meetings.stt)));
  const matters = (m: LocalModel) => m.state !== "missing" || m.done > 0 || !!m.problem || SPEECH.some((j) => isLocal(doing(settings, j), m.id));
  const some = more ? all : all.filter((m, i) => i < 3 || matters(m));
  return (
    <>
      {some.map((m) => (
        <Model key={m.id} m={m} best={best} />
      ))}
      {voices.map((m) => (
        <Model key={m.id} m={m} />
      ))}
      {some.length < all.length && (
        <button type="button" className="more inside" onClick={() => setMore(true)}>
          Show {all.length - some.length} more <Down size={14} />
        </button>
      )}
    </>
  );
}

// ---------------------------------------------------------------------------------------------
// Online
// ---------------------------------------------------------------------------------------------

/** The key goes in here, right below whom it is for. `anew`: it has one, and gets another one. */
function Entry({ s, kind, anew, close }: { s: Service; kind: Kind; anew: boolean; close: () => void }) {
  const { update } = useStore();
  const give = useGive();
  const k = useKey(
    s.id,
    (own) => {
      if (!anew) return give(s.id, kind, own);
      // What it does, and with which models, stays as it was.
      update((all) => void (all.providers[s.id] = own));
      close();
      say(s.id === "custom" ? "Your server is saved" : `The new key for ${s.name} is saved`);
    },
    anew,
  );
  return (
    <div
      className="entry"
      onKeyDown={(e) => {
        if (e.key !== "Escape") return sends(e, k);
        e.stopPropagation();
        close();
      }}
    >
      <div>
        <KeyField k={k} />
        <button type="button" className={k.is === "asks" ? "press waits" : "press"} disabled={!k.can} onClick={() => k.send()}>
          <Swap text={k.is === "asks" ? "Checking…" : k.is ? "It works" : anew ? "Save" : "Connect"} />
        </button>
      </div>
      <AboutKey k={k} />
    </div>
  );
}

const PARTS: Record<Kind, Job[][]> = { speech: [["dictation"], ["meeting_speech"]], text: [["polish", "command"], ["meeting_text"]] };
/** Its models, for each thing it does. */
function Uses({ id, kind }: { id: Account; kind: Kind }) {
  const { settings } = useStore();
  // Those that are done by the same model are chosen together.
  const parts = PARTS[kind]
    .map((to) => to.filter((j) => doing(settings, j).provider === id))
    .flatMap((to) => (new Set(to.map((j) => doing(settings, j).model)).size > 1 ? to.map((j) => [j]) : to.length ? [to] : []));
  return (
    <div className="uses">
      {parts.map((to) => (
        <div key={to.join()}>
          <span>{listed(to)}</span>
          <ModelPicker jobs={to} value={doing(settings, to[0])} label={`Model for ${listed(to).toLowerCase()}`} only={id} />
        </div>
      ))}
      {id === "chatgpt" && <UsingPlan />}
    </div>
  );
}

function ServiceRow({ s, kind }: { s: Service; kind: Kind }) {
  const { settings, update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const give = useGive();
  /** The field for its key is open: for the first one, or for another one. */
  const [asks, setAsks] = useState<"first" | "anew" | null>(null);
  const here = usable({ provider: s.id });
  const is = here && jobsOf(kind).some((j) => doing(settings, j).provider === s.id);
  const own = s.id === "custom";
  if (asks && here !== (asks === "anew")) setAsks(null);

  const leave = async () => {
    const jobs = [...SPEECH, ...TEXT].filter((j) => doing(settings, j).provider === s.id);
    const without = (m: Partial<ModelRef>) => m.provider !== s.id && usable(m);
    const fit = (all: Settings) => {
      all.providers[s.id] = { api_key: "", base_url: "" };
      fitModels(all, without, local);
    };
    const then = structuredClone(settings);
    fit(then);
    const lost = jobs.filter((j) => !without(doing(then, j)));
    const who = [...new Set(jobs.filter((j) => !lost.includes(j)).map((j) => nameOf(doing(then, j).provider)))];
    const text = lost.length ? `${listed(lost)} will need another model.` : `${listed(jobs)} will be done by ${who.join(" and ")}.`;
    if (jobs.length && !(await api.confirm(own ? "Disconnect your own server?" : `Remove the key for ${s.name}?`, text, own ? "Disconnect" : "Remove"))) return;
    update(fit);
  };
  const more = (
    <Popover
      align="end"
      button={(props) => (
        <IconButton aria-haspopup="menu" label={`More about ${s.name}`} {...props}>
          <More />
        </IconButton>
      )}
    >
      {(close) => (
        <>
          <MenuItem onClick={() => (close(), setAsks("anew"))}>{own ? "Change the address…" : "Change the key…"}</MenuItem>
          <MenuItem onClick={() => (close(), leave())}>{own ? "Disconnect" : "Remove the key"}</MenuItem>
        </>
      )}
    </Popover>
  );
  return (
    <div className="set service">
      <div className="line-of">
        <Logo of={s.id} lit={here || !!asks} />
        <div className="says">
          <b>{s.name}</b>
          <span className="p">{s[kind]!.about}</span>
        </div>
        <Does is={asks ? "opens" : is ? "is" : here ? "here" : "no"}>
          {here && !asks && more}
          {asks ? (
            <Button quiet onClick={() => setAsks(null)}>
              Cancel
            </Button>
          ) : is ? (
            <InUse />
          ) : here ? (
            <Button onClick={() => give(s.id, kind)}>Use this</Button>
          ) : (
            <Button aria-label={`Connect ${s.name}`} onClick={() => setAsks("first")}>
              {own ? "Add address" : "Add key"}
            </Button>
          )}
        </Does>
      </div>
      <Fits>
        <AnimatePresence initial={false}>
          {asks ? (
            <Under key="entry">
              <Entry s={s} kind={kind} anew={asks === "anew"} close={() => setAsks(null)} />
            </Under>
          ) : is ? (
            <Under key="uses">
              <Uses id={s.id} kind={kind} />
            </Under>
          ) : null}
        </AnimatePresence>
      </Fits>
    </div>
  );
}

function ChatGptRow() {
  const { signIn, status, busy } = useSignIn();
  const { settings } = useStore();
  const give = useGive();
  const ready = status?.access === "ready";
  const is = ready && TEXT.some((j) => doing(settings, j).provider === "chatgpt");
  const about = (): ReactNode => {
    if (ready) return status.email ?? "Signed in";
    if (status?.access === "plan_off") return <span className="wrong">OpenDictate may not use your plan. Sign in again and allow it.</span>;
    return serviceOf("chatgpt")!.text!.about;
  };
  const more = (
    <Popover
      align="end"
      button={(props) => (
        <IconButton aria-haspopup="menu" label="More about ChatGPT" {...props}>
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
            {ready && <MenuItem onClick={item(() => api.openUrl(USAGE_URL))}>Manage usage…</MenuItem>}
            {status?.known && (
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
    <div className="set service">
      <div className="line-of">
        <Logo of="chatgpt" lit={ready} />
        <div className="says">
          <b>ChatGPT</b>
          <span className="p">{about()}</span>
        </div>
        <Does is={busy ? "asks" : is ? "is" : ready ? "here" : "no"}>
          {(ready || status?.known) && !busy && more}
          {busy ? <InBrowser /> : is ? <InUse /> : ready ? <Button onClick={() => give("chatgpt", "text")}>Use this</Button> : <ContinueWithChatGpt bare />}
        </Does>
      </div>
      {status?.unsaved && (
        <p className="wrong inside">This could not be saved; the disk may be full. OpenDictate keeps trying. {ready ? "If you quit before it succeeds, you have to sign in again." : "Wait until this message is gone before you quit."}</p>
      )}
      <Fits>
        <AnimatePresence initial={false}>
          {is && (
            <Under key="uses">
              <Uses id="chatgpt" kind="text" />
            </Under>
          )}
        </AnimatePresence>
      </Fits>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------
// Both, side by side
// ---------------------------------------------------------------------------------------------

/** Where the voice goes. It has to be true at any time. */
function voiceGoes({ settings, usable, local }: World, way: Way): string {
  const [d, m] = SPEECH.map((j) => doing(settings, j)).map((r) => (usable(r) ? r.provider : ""));
  const online = (id: string) => !!id && id !== "local";
  if (way === "online" && !online(d) && !online(m)) return d ? `Connect one of them. Until then, this ${computer} does it.` : "Connect one of them, and it can begin.";
  if (way === "here" && d !== "local" && m !== "local") {
    if (local.models.some((x) => onItsWay(x) && x.tasks.length)) return online(d) ? `Until the download is done, ${nameOf(d)} does it.` : "It can begin as soon as the download is done.";
    return d ? `Download one of them. Until then, ${nameOf(d)} does it.` : "Download one of them, and it can begin.";
  }
  const passes = [d, m].includes("openrouter") ? " OpenRouter passes it on to whoever runs the model." : "";
  if (d === m) return d === "local" ? `It works offline and without an account. Your voice never leaves this ${computer}.` : `Your voice is sent to ${nameOf(d)}${passes ? "." : ", and to nobody else."}${passes}`;
  const goes = (id: string) => (id === "local" ? `stays on this ${computer}` : id ? `is sent to ${nameOf(id)}` : "needs a model first");
  return `What you dictate ${goes(d)}. What is said in meetings ${goes(m)}.${passes}`;
}
/** Where the text goes. */
function textGoes({ settings, usable }: World): string {
  const by = [...new Set(TEXT.map((j) => doing(settings, j)).filter(usable).map((r) => r.provider))];
  if (!by.length) return "Without one, it types what you say word for word, and meetings have no summary.";
  if (by.length > 1) return "Only the text is sent.";
  const stays = SPEECH.every((j) => isLocal(doing(settings, j)));
  return `Only the text is sent to ${nameOf(by[0])}${stays ? ", never your voice" : ""}.`;
}

/** What did the work before somebody looked at the other way. */
const before: Partial<Record<Way, ModelRef[]>> = {};
function Speech() {
  const w = useWorld();
  const { settings, usable, local } = w;
  const choose = useChoose();
  const give = useGive();
  const now = SPEECH.map((j) => doing(settings, j));
  const is: Way = isLocal(now[0]) || local.models.some((m) => onItsWay(m) && m.tasks.includes("dictation")) ? "here" : "online";
  // As long as nothing there could do it, everything stays as it was.
  const [asked, setAsked] = useState<Way | null>(null);
  const way = asked ?? is;
  const go = (to: Way) => {
    setAsked(to);
    if (now.every(usable)) before[is] = now;
    const last = before[to];
    if (last?.every(usable)) return SPEECH.forEach((j, i) => choose(j, last[i]));
    if (to === "online") {
      const s = servicesFor("speech").find((s) => usable({ provider: s.id }));
      if (s) give(s.id, "speech");
      return;
    }
    const m = local.models.find((m) => m.kind === "speech" && m.state === "here");
    if (m) SPEECH.forEach((j) => choose(j, { provider: "local", model: m.id }));
  };
  return (
    <>
      <Ways value={way} set={go} />
      <div className="card">
        <Fits>
          <AnimatePresence mode="popLayout" initial={false}>
            <motion.div key={way} initial={{ opacity: 0, x: way === "online" ? 18 : -18 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, transition: { duration: 0.1 } }} transition={soft}>
              {way === "here" ? <Here /> : servicesFor("speech").map((s) => <ServiceRow key={s.id} s={s} kind="speech" />)}
            </motion.div>
          </AnimatePresence>
        </Fits>
      </div>
      <p className="note">
        <Swap text={voiceGoes(w, way)} />
      </p>
    </>
  );
}

function Text() {
  const w = useWorld();
  return (
    <>
      <div className="card">{servicesFor("text").map((s) => (s.id === "chatgpt" ? <ChatGptRow key={s.id} /> : <ServiceRow key={s.id} s={s} kind="text" />))}</div>
      <p className="note">
        <Swap text={textGoes(w)} />
      </p>
    </>
  );
}

// ---------------------------------------------------------------------------------------------
// Every task by itself
// ---------------------------------------------------------------------------------------------

/** Below a job: what it is, or what is missing. */
function About({ job, children }: { job: Job; children?: string }) {
  const { settings } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const nameOf = useModelName();
  const { signIn, status } = useSignIn();
  const value = doing(settings, job);
  const works = usable(value);
  const task: LocalTask | null = job === "dictation" ? "dictation" : job === "meeting_speech" ? "meetings" : null;
  const coming = local.models.find((m) => m.kind === "speech" && ((task && m.tasks.includes(task)) || isLocal(value, m.id)) && onItsWay(m));

  if (coming) {
    const how = coming.state === "trying" ? "is being tried out" : `is on its way, ${percent(coming)}`;
    return `${coming.name} ${how}. ${works ? `Until then ${nameOf(job, value)} goes on.` : "Until then nothing is written down."}`;
  }
  if (works) return value.provider === "chatgpt" ? <UsingPlan /> : (children ?? null);
  if (!value.provider)
    return job === "polish" ? "Nobody does that: what you say is typed as it was heard." : job === "command" ? "Nobody does that. With a model, you can change and write texts by voice." : "Meetings are written down, but not summed up.";
  if (value.provider === "local") return <span className="wrong">{nameOf(job, value)} isn’t on this {computer}. Download it above, or choose another one.</span>;
  if (value.provider === "chatgpt")
    return (
      <>
        <span className="wrong">{status?.access === "plan_off" ? "OpenDictate may not use your plan yet." : "You are not signed in."}</span> <Link onClick={() => signIn()}>Continue with ChatGPT</Link>
      </>
    );
  return <span className="wrong">{value.provider === "custom" ? "The address of your server is missing." : `There is no key for ${serviceOf(value.provider)?.name} yet.`}</span>;
}

/** A model, and right beside it how much it thinks before it answers. */
function TextModel({ job, level }: { job: Job; level: (s: Settings, v?: Reasoning) => Reasoning }) {
  const { settings, update } = useStore();
  const value = doing(settings, job);
  const label = NAMES[job].toLowerCase();
  return (
    <>
      {thinks(value) && <Thinking label={`Thinking for ${label}`} value={level(settings)} set={(v) => update((s) => void level(s, v))} />}
      <ModelPicker jobs={[job]} value={value} label={`Model for ${label}`} />
    </>
  );
}

export const Models: PageOf = {
  tab: "models",
  cards: [
    {
      title: "Speech to text",
      bare: true,
      rows: { speech: { title: "Speech to text", below: () => <Speech />, words: `on this ${computer} online local offline private download whisper parakeet cohere privacy voice openrouter openai groq mistral own server api key` } },
    },
    {
      title: "Tidying up, commands and summaries",
      bare: true,
      rows: { services: { title: "Tidying up, commands and summaries", below: () => <Text />, words: "account api key provider chatgpt openrouter openai groq mistral gemini anthropic claude own server ollama lm studio sign in ai model" } },
    },
  ],
  more: "Choose a model for each task",
  rare: [
    {
      note: "Beside a model: how much it thinks before it answers. More helps with tricky texts, but takes longer.",
      rows: {
        m_dictation: {
          name: NAMES.dictation,
          title: "Model for dictation",
          hint: <About job="dictation" />,
          control: ({ settings: s }) => <ModelPicker jobs={["dictation"]} value={s.dictation.stt} label="Model for dictation" />,
          words: "model speech to text whisper",
        },
        m_meetings: {
          name: NAMES.meeting_speech,
          title: "Model for meetings",
          hint: <About job="meeting_speech" />,
          control: ({ settings: s }) => <ModelPicker jobs={["meeting_speech"]} value={s.meetings.stt} label="Model for meetings" />,
          words: "model speech to text diarize speakers",
        },
        m_clean: {
          name: NAMES.polish,
          title: "Model for tidying up",
          hint: ({ settings: s }) =>
            s.dictation.polish ? (
              <About job="polish">{thinks(s.dictation.polish_model) && ["low", "medium", "high"].includes(s.dictation.polish_reasoning) ? "Every dictation waits until it has thought." : undefined}</About>
            ) : (
              "Turned off under Dictation."
            ),
          control: () => <TextModel job="polish" level={(s, v) => (s.dictation.polish_reasoning = v ?? s.dictation.polish_reasoning)} />,
          words: "model polish llm thinking reasoning effort clean-up",
        },
        m_command: {
          name: NAMES.command,
          title: "Model for commands",
          hint: <About job="command" />,
          control: () => <TextModel job="command" level={(s, v) => (s.command.reasoning = v ?? s.command.reasoning)} />,
          words: "model llm thinking reasoning effort",
        },
        m_summary: {
          name: NAMES.meeting_text,
          title: "Model for summaries",
          hint: <About job="meeting_text">And for questions about meetings.</About>,
          control: () => <TextModel job="meeting_text" level={(s, v) => (s.meetings.reasoning = v ?? s.meetings.reasoning)} />,
          words: "model llm record thinking reasoning effort questions",
        },
      },
    },
  ],
};

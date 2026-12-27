import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errorText, type LocalModel, type LocalTask, type ModelInfo, type ModelRef, type ProviderId, type Reasoning } from "../lib/api";
import { assign, doing, localNote, modelName, size, suggestions, type Job } from "../lib/catalog";
import { isEnter } from "../lib/keys";
import { useChatGpt, useLocal } from "../lib/live";
import { useNav } from "../lib/nav";
import { computer } from "../lib/platform";
import { serviceOf } from "../lib/services";
import { useStore, useUsable } from "../lib/store";
import { Pick } from "./controls";
import { Search, Tick, UpDown } from "./icons";
import { Mark } from "./logos";
import { full, Moon } from "./Moon";
import { Swap } from "./parts";
import { cx, Popover } from "./ui";

/** What a provider is called next to a model. */
export const providerOf = (id: ProviderId | "") => (id === "local" ? `This ${computer}` : (serviceOf(id)?.short ?? serviceOf(id)?.name ?? id));

/** What a model is called, wherever it runs. */
export function useModelName(): (job: Job, model: ModelRef) => string {
  const local = useLocal();
  return (job, { provider, model }) => (!provider ? (job === "meeting_text" ? "Nobody" : "") : provider === "local" ? (local.find(model)?.name ?? model) : modelName(job, provider, model));
}

export const taskOf = (job: Job): LocalTask | null => (job === "dictation" ? "dictation" : job === "meeting_speech" ? "meetings" : null);

/** Chooses a model for a job. One that isn't on this computer yet is downloaded first; what does
 *  the job now goes on doing it until then, if it can. */
export function useChoose(): (job: Job, model: ModelRef) => void {
  const { settings, update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  return (job, model) => {
    if (model.provider !== "local" || local.find(model.model)?.state === "here" || !usable(doing(settings, job))) update((s) => assign(s, job, model));
    const task = taskOf(job);
    if (task) (model.provider === "local" ? api.localFetch(model.model, [task]) : api.localForget(task)).catch(console.error);
  };
}

/** Whose model it is. */
const Whose = ({ id }: { id: ProviderId }) => (id === "local" ? <Moon size={14} rows={5} goal={full()} dark={0} /> : <Mark of={id} size={14} />);

/** Who does a job: a model, and where it runs. `only`: of this service. */
export function ModelPicker({ jobs, value, label, only }: { jobs: Job[]; value: ModelRef; label: string; only?: ProviderId }) {
  const name = useModelName()(jobs[0], value);
  const choose = useChoose();
  return (
    <Popover
      align="end"
      most={430}
      className="models"
      button={(props) => (
        <button type="button" className={cx("pick", props["aria-expanded"] && "on")} aria-haspopup="menu" aria-label={`${label}: ${name || "nothing chosen"}`} {...props}>
          {value.provider && !only && <Whose id={value.provider} />}
          <Swap text={name || "Choose…"} />
          <UpDown size={13} />
        </button>
      )}
    >
      {(close) => (
        <Models
          job={jobs[0]}
          value={value}
          only={only}
          choose={(m) => {
            close();
            jobs.forEach((job) => choose(job, m));
          }}
          close={close}
        />
      )}
    </Popover>
  );
}

/** The full lists of the providers, for each of their accounts. */
const seen = new Map<string, ModelInfo[]>();

/** Asks everyone who can be asked for all of their models. */
function useLists(able: ProviderId[], speech: boolean) {
  const { settings } = useStore();
  const chatgpt = useChatGpt();
  // Another key, server or account has other models.
  const keyOf = (id: ProviderId) => JSON.stringify([id, speech, id === "chatgpt" ? chatgpt?.email : id !== "local" && settings.providers[id]]);
  const [, arrived] = useState(0);
  const [problems, setProblems] = useState<Partial<Record<ProviderId, string>>>({});
  const all = able.filter((id) => id !== "local").map((id) => [id, keyOf(id)] as const);
  useEffect(() => {
    let live = true;
    for (const [id, key] of all) {
      if (seen.has(key)) continue;
      api.listModels(id, speech ? "stt" : "llm").then(
        (l) => {
          seen.set(key, l);
          if (live) arrived((n) => n + 1);
        },
        (e) => live && setProblems((p) => ({ ...p, [id]: errorText(e) })),
      );
    }
    return () => void (live = false);
  }, [JSON.stringify(all)]);
  return { of: (id: ProviderId) => seen.get(keyOf(id)), problems };
}

function Models({ job, value, only, choose, close }: { job: Job; value: ModelRef; only?: ProviderId; choose: (m: ModelRef) => void; close: () => void }) {
  const { providers, settings } = useStore();
  const { go } = useNav();
  const usable = useUsable();
  const local = useLocal();
  const speech = !!taskOf(job);
  const able = providers.filter((p) => (speech ? p.stt !== "none" : p.llm) && (only ? p.id === only : p.id === "local" || usable({ provider: p.id }))).map((p) => p.id);
  const lists = useLists(able, speech);
  const [query, setQuery] = useState("");
  const list = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  // Once it is where it belongs: a field that takes the focus before would scroll the page.
  useEffect(() => {
    field.current?.focus({ preventScroll: true });
    const on = list.current?.querySelector<HTMLElement>('[aria-checked="true"]');
    const box = list.current?.closest<HTMLElement>(".roll");
    if (on && box) box.scrollTop = on.offsetTop - 120;
  }, []);

  const words = query.trim().toLowerCase();
  const fits = (...texts: string[]) => !words || texts.some((t) => t.toLowerCase().includes(words));
  const groups = able.map((id) => {
    const full = lists.of(id) ?? [];
    const price = (model: string) => full.find((m) => m.id === model)?.price;
    const good = suggestions(job, id);
    const known = new Set(good.map((s) => s.id));
    const rows = good.filter((s) => fits(s.id, s.name)).map((s) => ({ id: s.id, name: s.name, note: [s.note, price(s.id)].filter(Boolean).join(", ") }));
    // Without a search the ones worth having, and the one that is used. Of a service we know
    // nothing about, some.
    const others = full.filter((m) => !known.has(m.id) && fits(m.id, m.name) && (words || !good.length || id === "custom" || (value.provider === id && value.model === m.id)));
    return { id, rows: [...rows, ...others.slice(0, words ? 120 : 12).map((m) => ({ id: m.id, name: m.id, note: m.price ?? "" }))] };
  });
  const here = only ? [] : local.models.filter((m) => m.kind === "speech" && fits(m.id, m.name, m.by, `this ${computer}`, "local"));
  const exact = groups.some((g) => g.rows.some((r) => r.id.toLowerCase() === words));
  // A model none of the lists knows can still be named.
  const typed = words && !exact ? able.filter((id) => id !== "local" && id !== "chatgpt") : [];
  const spoken = (job === "meeting_speech" && settings.meetings.language) || settings.dictation.language;

  const row = (provider: ProviderId | "", id: string, name: string, note?: ReactNode, extra?: string) => {
    const on = value.provider === provider && value.model === id;
    return (
      <button key={`${provider}/${id}`} type="button" role="menuitemradio" aria-checked={on} className={cx(!!note && "noted")} title={provider === "local" || !id ? undefined : id} onClick={() => choose({ provider, model: id })}>
        <span className="ticks">{on && <Tick size={14} />}</span>
        <span>
          {name}
          {note && <small>{note}</small>}
        </span>
        {extra && !on && <kbd>{extra}</kbd>}
      </button>
    );
  };
  return (
    <div ref={list}>
      <label className="seeks">
        <Search size={14} />
        <input
          ref={field}
          type="text"
          value={query}
          spellCheck={false}
          autoComplete="off"
          placeholder={speech ? "Find a model" : "Find a model, or type its ID"}
          aria-label="Find a model"
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (!isEnter(e) || !words) return;
            e.preventDefault();
            list.current?.querySelector<HTMLElement>("[role^=menuitem]")?.click();
          }}
        />
      </label>
      {speech && here.length > 0 && (
        <>
          <p className="group-of">
            <Whose id="local" /> On this {computer}
          </p>
          {here.map((m) => row("local", m.id, m.name, aboutLocal(m, spoken), m.state === "missing" ? size(m.size) : undefined))}
        </>
      )}
      {groups.map(
        ({ id, rows }) =>
          id !== "local" &&
          (rows.length > 0 || lists.problems[id]) && (
            <div key={id}>
              {!only && (
                <p className="group-of">
                  <Whose id={id} /> {serviceOf(id)?.name}
                </p>
              )}
              {rows.map((r) => row(id, r.id, r.name, r.note))}
              {lists.problems[id] && <p className="nothing">Its other models can’t be listed: {lists.problems[id]}</p>}
            </div>
          ),
      )}
      {job === "meeting_text" && !words && !only && (
        <>
          {able.length > 0 && <hr />}
          {row("", "", "Nobody", "Meetings are written down, but not summed up")}
        </>
      )}
      {typed.length > 0 && <p className="group-of">By its ID</p>}
      {typed.map((id) => row(id, query.trim(), `“${query.trim()}”`, `From ${serviceOf(id)?.name}`))}
      {!words && !only && (
        <>
          <hr />
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              close();
              go({ page: "settings", tab: "models", find: speech ? "speech" : "services" });
            }}
          >
            Connect another service…
          </button>
        </>
      )}
    </div>
  );
}

/** What there is to say about a model of this computer, for somebody who speaks `spoken`. */
function aboutLocal(m: LocalModel, spoken: string): string {
  if (m.state === "coming") return `On its way, ${percent(m)} of ${size(m.size)}`;
  if (m.state === "trying") return "Being tried out";
  const strange = spoken && spoken !== "auto" && !m.languages.includes(spoken);
  return strange ? "Doesn’t know the language you speak" : localNote(m);
}
export const percent = (m: LocalModel) => `${Math.floor((m.done / m.size) * 100)}%`;

// ---------------------------------------------------------------------------------------------
// How much a model thinks
// ---------------------------------------------------------------------------------------------

const LEVELS: { value: Reasoning; name: string; hint: string }[] = [
  { value: "off", name: "No thinking", hint: "Answers at once" },
  { value: "low", name: "Low thinking", hint: "Thinks briefly" },
  { value: "medium", name: "Medium thinking", hint: "Takes its time" },
  { value: "high", name: "High thinking", hint: "Takes longest, and most tokens" },
  { value: "default", name: "Model’s choice", hint: "What it does by itself" },
];

/** OpenDictate can tell the models of these three how much to think. Those of the others decide by
 *  themselves. */
export const thinks = (m: ModelRef) => ["chatgpt", "openrouter", "openai"].includes(m.provider);

function Level({ value }: { value: Reasoning }) {
  const n = ["off", "low", "medium", "high"].indexOf(value);
  return (
    <svg className="level" width="14" height="14" viewBox="0 0 14 14" fill="currentColor" aria-hidden="true">
      {[5, 8.5, 12].map((h, i) => (
        <rect key={h} x={0.6 + i * 4.8} y={13 - h} width="2.8" height={h} rx="1.4" opacity={i < n ? 1 : n < 0 ? 0.6 : 0.28} />
      ))}
    </svg>
  );
}

/** Beside a model: how much it thinks before it answers. */
export function Thinking({ value, set, label }: { value: Reasoning; set: (v: Reasoning) => void; label: string }) {
  return <Pick label={label} value={value} set={set} options={LEVELS.map((l) => ({ ...l, mark: <Level value={l.value} /> }))} />;
}

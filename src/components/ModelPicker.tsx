import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errorText, type LocalModel, type LocalTask, type ModelInfo, type ModelRef, type ProviderId, type Reasoning } from "../lib/api";
import { localNote, modelName, size, suggestions, type Job } from "../lib/catalog";
import { isEnter } from "../lib/keys";
import { useChatGpt, useLocal } from "../lib/live";
import { useNav } from "../lib/nav";
import { computer } from "../lib/platform";
import { useStore, useUsable } from "../lib/store";
import { Down, Search, Tick } from "./icons";
import { MenuItem, Pick, Popover } from "./ui";

/** What a provider is called next to a model. */
export function useProviderName(): (id: ProviderId | "") => string {
  const { providers } = useStore();
  return (id) => (id === "local" ? `This ${computer}` : id === "custom" ? "Own server" : (providers.find((p) => p.id === id)?.name ?? id));
}

/** What a model is called, wherever it runs. */
export function useModelName(): (job: Job, model: ModelRef) => string {
  const local = useLocal();
  return (job, { provider, model }) => (!provider ? (job === "meeting_text" ? "Nobody" : "") : provider === "local" ? (local.find(model)?.name ?? model) : modelName(job, provider, model));
}

const taskOf = (job: Job): LocalTask | null => (job === "dictation" ? "dictation" : job === "meeting_speech" ? "meetings" : null);

/** Chooses a model for a job. One that isn't on this computer yet is downloaded first; what does
 *  the job now goes on doing it until then, if it can. */
export function useChoose(): (job: Job, model: ModelRef) => void {
  const { settings, update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  return (job, model) => {
    const now = { dictation: settings.dictation.stt, meeting_speech: settings.meetings.stt, polish: settings.dictation.polish_model, command: settings.command.llm, meeting_text: settings.meetings.llm }[job];
    if (model.provider !== "local" || local.find(model.model)?.state === "here" || !usable(now))
      update((s) => {
        if (job === "dictation") s.dictation.stt = model;
        else if (job === "meeting_speech") s.meetings.stt = model;
        else if (job === "polish") s.dictation.polish_model = model;
        else if (job === "command") s.command.llm = model;
        else s.meetings.llm = model;
      });
    const task = taskOf(job);
    if (task) (model.provider === "local" ? api.localFetch(model.model, [task]) : api.localForget(task)).catch(console.error);
  };
}

/** Who does a job: a model, and where it runs. */
export function ModelPicker({ job, value, label }: { job: Job; value: ModelRef; label: string }) {
  const provider = useProviderName();
  const name = useModelName()(job, value);
  const choose = useChoose();
  return (
    <Popover
      align="end"
      most={430}
      className="models"
      button={(props) => (
        <button type="button" className="pick" aria-haspopup="menu" aria-label={`${label}: ${name}`} {...props}>
          <span>
            {name || "Choose a model"}
            {value.provider && <small>{provider(value.provider)}</small>}
          </span>
          <Down />
        </button>
      )}
    >
      {(close) => (
        <Models
          job={job}
          value={value}
          choose={(m) => {
            close();
            choose(job, m);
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

function Models({ job, value, choose, close }: { job: Job; value: ModelRef; choose: (m: ModelRef) => void; close: () => void }) {
  const { providers, settings } = useStore();
  const { go } = useNav();
  const usable = useUsable();
  const local = useLocal();
  const nameOf = useProviderName();
  const speech = !!taskOf(job);
  const able = providers.filter((p) => (speech ? p.stt !== "none" : p.llm) && (p.id === "local" || usable({ provider: p.id }))).map((p) => p.id);
  const lists = useLists(able, speech);
  const [query, setQuery] = useState("");
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector('[aria-checked="true"]')?.scrollIntoView({ block: "center" });
  }, []);

  const words = query.trim().toLowerCase();
  const fits = (...texts: string[]) => !words || texts.some((t) => t.toLowerCase().includes(words));
  const groups = able.map((id) => {
    const full = lists.of(id) ?? [];
    const price = (model: string) => full.find((m) => m.id === model)?.price;
    const good = suggestions(job, id);
    const known = new Set(good.map((s) => s.id));
    const rows = good.filter((s) => fits(s.id, s.name)).map((s) => ({ id: s.id, name: s.name, note: [s.note, price(s.id)].filter(Boolean).join(", ") }));
    // Without a search the ones worth having, and the one that is used.
    const others = full.filter((m) => !known.has(m.id) && fits(m.id, m.name) && (words || (value.provider === id && value.model === m.id)));
    return { id, rows: [...rows, ...others.slice(0, 120).map((m) => ({ id: m.id, name: m.id, note: m.price ?? "" }))] };
  });
  const here = local.models.filter((m) => m.kind === "speech" && fits(m.id, m.name, m.by, `this ${computer}`, "local"));
  const exact = groups.some((g) => g.rows.some((r) => r.id.toLowerCase() === words));
  // A model none of the lists knows can still be named.
  const typed = words && !exact ? able.filter((id) => id !== "local" && id !== "chatgpt") : [];
  const spoken = (job === "meeting_speech" && settings.meetings.language) || settings.dictation.language;

  const row = (provider: ProviderId | "", id: string, name: string, note?: ReactNode, extra?: string) => {
    const on = value.provider === provider && value.model === id;
    return (
      <button key={`${provider}/${id}`} type="button" role="menuitemradio" aria-checked={on} title={provider === "local" || !id ? undefined : id} onClick={() => choose({ provider, model: id })}>
        <span>
          {name}
          {note && <small>{note}</small>}
        </span>
        {extra && !on && <kbd>{extra}</kbd>}
        {on && <Tick />}
      </button>
    );
  };
  return (
    <div ref={list}>
      <label className="find">
        <Search />
        <input
          autoFocus
          type="text"
          value={query}
          spellCheck={false}
          autoComplete="off"
          placeholder={speech ? "Find a model" : "Find a model, or type its ID"}
          aria-label="Find a model"
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            const first = list.current?.querySelector<HTMLElement>("[role^=menuitem]");
            if (e.key === "ArrowDown") {
              e.preventDefault();
              first?.focus();
            } else if (isEnter(e) && words) first?.click();
          }}
        />
      </label>
      {speech && here.length > 0 && (
        <>
          <h4>On this {computer}</h4>
          {here.map((m) => row("local", m.id, m.name, aboutLocal(m, spoken), m.state === "missing" ? size(m.size) : undefined))}
        </>
      )}
      {groups.map(
        ({ id, rows }) =>
          id !== "local" &&
          (rows.length > 0 || lists.problems[id]) && (
            <div key={id}>
              <h4>{nameOf(id)}</h4>
              {rows.map((r) => row(id, r.id, r.name, r.note))}
              {lists.problems[id] && <p className="none">Its other models can’t be listed: {lists.problems[id]}</p>}
            </div>
          ),
      )}
      {job === "meeting_text" && !words && (
        <>
          {able.length > 0 && <hr />}
          {row("", "", "Nobody", "Meetings are written down, but not summed up")}
        </>
      )}
      {typed.length > 0 && <h4>By its ID</h4>}
      {typed.map((id) => row(id, query.trim(), `“${query.trim()}”`, `From ${nameOf(id)}`))}
      {!words && (
        <>
          <hr />
          <MenuItem
            onClick={() => {
              close();
              go({ page: "settings", tab: "models", find: "accounts" });
            }}
          >
            Connect another account…
          </MenuItem>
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
  return strange ? "Doesn’t know the language you speak" : (localNote(m.id) ?? "");
}
export const percent = (m: LocalModel) => `${Math.floor((m.done / m.size) * 100)}%`;

// ---------------------------------------------------------------------------------------------
// How much a model thinks
// ---------------------------------------------------------------------------------------------

const LEVELS: { value: Reasoning; label: string; note: string }[] = [
  { value: "off", label: "Off", note: "Answers at once" },
  { value: "low", label: "Low", note: "Thinks briefly" },
  { value: "medium", label: "Medium", note: "Takes its time" },
  { value: "high", label: "High", note: "Takes the longest, and the most tokens" },
  { value: "default", label: "Model’s choice", note: "What it does by itself" },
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
export function Thinking({ value, onChange, label }: { value: Reasoning; onChange: (v: Reasoning) => void; label: string }) {
  const name = LEVELS.find((l) => l.value === value)?.label ?? value;
  return (
    <Pick
      label={label}
      value={value}
      onChange={onChange}
      icon={<Level value={value} />}
      shown={
        value === "default" ? (
          name
        ) : (
          <>
            {value === "off" ? "No" : name} <small>thinking</small>
          </>
        )
      }
      options={["Thinking", ...LEVELS.map((l) => ({ ...l, icon: <Level value={l.value} /> }))]}
    />
  );
}

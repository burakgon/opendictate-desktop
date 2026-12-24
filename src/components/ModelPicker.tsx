import { useEffect, useMemo, useState } from "react";
import { api, errorText, type ModelInfo, type ModelRef, type ProviderId } from "../lib/api";
import { firstModel, modelName, suggestions, type Job } from "../lib/catalog";
import { isEnter } from "../lib/keys";
import { useChatGpt } from "../lib/live";
import { useNav } from "../lib/nav";
import { providerName, useStore, useUsable } from "../lib/store";
import { UsingPlan, useSignIn } from "./ChatGpt";
import { Down } from "./icons";
import { Link, Popover, Select, cx } from "./ui";

const seen = new Map<string, ModelInfo[]>();

/** Who does a job: the provider and its model. */
export function ModelPicker({ job, value, onChange }: { job: Job; value: ModelRef; onChange: (v: ModelRef) => void }) {
  const { providers } = useStore();
  const { route, go } = useNav();
  const usable = useUsable();
  const { signIn, status } = useSignIn();
  const speech = job === "dictation" || job === "meeting_speech";
  const able = providers.filter((p) => (speech ? p.stt !== "none" : p.llm));
  const ready = usable(value.provider);

  return (
    <div>
      <div className="flex flex-wrap gap-2">
        <Select<ProviderId>
          label="Provider"
          className="w-44"
          value={value.provider}
          onChange={(provider) => onChange({ provider, model: firstModel(job, provider) })}
          options={able.map((p) => ({ value: p.id, label: usable(p.id) ? p.name : `${p.name} (not set up)` }))}
        />
        <Popover
          className="w-[430px]"
          button={(props) => (
            <button {...props} type="button" className="control press flex w-72 items-center justify-between gap-2 pl-2.5 pr-2 text-left">
              <span className={cx("truncate", !value.model && "text-ink-3")}>{modelName(job, value.provider, value.model) || "Choose a model"}</span>
              <span className="text-ink-2">
                <Down size={12} />
              </span>
            </button>
          )}
        >
          {(close) => (
            <Models
              job={job}
              provider={value.provider}
              ready={ready}
              current={value.model}
              pick={(model) => {
                onChange({ ...value, model });
                close();
              }}
            />
          )}
        </Popover>
      </div>
      {value.provider === "chatgpt" ? (
        <div className="mt-1.5 text-small">
          {ready ? (
            <UsingPlan />
          ) : (
            <span className="text-amber">
              {status?.access === "plan_off" ? "OpenDictate may not use your plan yet." : "You are not signed in."} <Link onClick={() => signIn()}>Continue with ChatGPT</Link>
            </span>
          )}
        </div>
      ) : (
        !ready && (
          <div className="mt-1 text-small text-amber">
            {value.provider === "custom" ? "The address of your server is missing." : `There is no key for ${providerName(providers, value.provider)} yet.`}{" "}
            <Link
              onClick={() => {
                const to = () => document.getElementById(`account-${value.provider}`)?.querySelector("input")?.focus();
                if (route.page === "settings" && route.tab === "models") return to();
                go({ page: "settings", tab: "models" });
                window.setTimeout(to, 50);
              }}
            >
              Add it
            </Link>
          </div>
        )
      )}
    </div>
  );
}

/** Which model does a job, and the way to where that is chosen. */
export function ModelLine({ job, value }: { job: Job; value: ModelRef }) {
  const { providers } = useStore();
  const { go } = useNav();
  return (
    <>
      <span>
        {modelName(job, value.provider, value.model)} <span className="text-ink-2">from {providerName(providers, value.provider)}</span>
      </span>
      <Link onClick={() => go({ page: "settings", tab: "models" })}>Change</Link>
    </>
  );
}

function Models({ job, provider, ready, current, pick }: { job: Job; provider: ProviderId; ready: boolean; current: string; pick: (id: string) => void }) {
  const speech = job === "dictation" || job === "meeting_speech";
  const { settings } = useStore();
  const chatgpt = useChatGpt();
  // Another key, server or account has other models.
  const key = JSON.stringify([provider, speech, provider === "chatgpt" ? chatgpt?.email : settings.providers[provider]]);
  const [query, setQuery] = useState("");
  const [models, setModels] = useState<ModelInfo[] | null>(seen.get(key) ?? null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (!ready || seen.has(key)) return;
    api.listModels(provider, speech ? "stt" : "llm").then(
      (l) => {
        seen.set(key, l);
        setModels(l);
      },
      (e) => setProblem(errorText(e)),
    );
  }, [key, ready, provider, speech]);

  const words = query.trim().toLowerCase();
  const fits = (...texts: string[]) => !words || texts.some((t) => t.toLowerCase().includes(words));
  const [good, others] = useMemo(() => {
    const picked = suggestions(job, provider);
    const ids = new Set(picked.map((s) => s.id));
    return [picked.filter((s) => fits(s.id, s.name)), (models ?? []).filter((m) => !ids.has(m.id) && fits(m.id, m.name))];
  }, [job, provider, models, words]);
  const price = (id: string) => models?.find((m) => m.id === id)?.price;

  const row = (id: string, name: string, note?: string | null) => (
    <button
      key={id}
      type="button"
      title={id}
      onClick={() => pick(id)}
      className={cx("flex w-full items-baseline justify-between gap-4 rounded-md px-2.5 py-1 text-left hover:bg-well", id === current && "font-medium")}
    >
      <span className="truncate">{name}</span>
      <span className="shrink-0 text-small font-normal text-ink-2">{note}</span>
    </button>
  );

  return (
    <div>
      <div className="sticky top-0 bg-raised px-3.5 pb-1.5 pt-2.5">
        <input
          autoFocus
          className="bare w-full"
          value={query}
          spellCheck={false}
          placeholder="Find a model, or type its ID"
          aria-label="Find a model"
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => isEnter(e) && words && pick(good[0]?.id ?? others.find((m) => m.id.toLowerCase() === words)?.id ?? query.trim())}
        />
      </div>
      <div className="max-h-[340px] overflow-y-auto border-t border-rule p-1">
        {good.map((s) => row(s.id, s.name, [s.note, price(s.id)].filter(Boolean).join(", ")))}
        {good.length > 0 && others.length > 0 && <div className="mx-2.5 my-1 h-px bg-rule" />}
        {others.slice(0, 250).map((m) => row(m.id, m.id, m.price))}
        {!good.length && !others.length && words && <div className="px-2.5 py-1.5 text-ink-2">Press Enter to use “{query.trim()}”.</div>}
        {!models && !problem && ready && <div className="px-2.5 py-1.5 text-ink-2">Loading the full list…</div>}
        {problem && <div className="px-2.5 py-1.5 text-small text-amber">{problem}</div>}
      </div>
    </div>
  );
}

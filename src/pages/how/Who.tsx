// Who does a step: all models there are for it, on this computer and online, and those one could connect.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ContinueWithChatGpt, useSignIn } from "../../components/ChatGpt";
import { Plus, Save, Search, Tick } from "../../components/icons";
import { Logo } from "../../components/logos";
import { aboutLocal, percent, useChoices, useChoose, Whose } from "../../components/ModelPicker";
import { full, Moon, none, upTo, writes } from "../../components/Moon";
import { AboutKey, KeyField, sends, useKey } from "../../components/Online";
import { Fits, Swap } from "../../components/parts";
import { Switcher } from "../../components/Switcher";
import { Button, cx } from "../../components/ui";
import { api, type Account, type LocalModel, type ModelRef } from "../../lib/api";
import { recommended, size, SPEECH, type Job } from "../../lib/catalog";
import { isEnter } from "../../lib/keys";
import { useLocal } from "../../lib/live";
import { soft } from "../../lib/move";
import { computer } from "../../lib/platform";
import { failed } from "../../lib/say";
import { serviceOf, servicesFor, type Kind } from "../../lib/services";
import { useStore } from "../../lib/store";
import { useGiveOne } from "../../lib/writers";

export const kindOf = (job: Job): Kind => (SPEECH.includes(job) ? "speech" : "text");

/** One model. What is used has a tick; one that has to be downloaded says how much that is. */
function Take({ on, sign, name, note, wrong, end, id, onClick }: { on: boolean; sign?: ReactNode; name: string; note?: ReactNode; wrong?: boolean; end?: ReactNode; id?: string; onClick: () => void }) {
  return (
    <button type="button" className={cx("who-row", on && "on", !!sign && "signed")} aria-pressed={on} title={id} data-in onClick={onClick}>
      {sign}
      <span>
        <b>{name}</b>
        {note && <small className={cx(wrong && "wrong")}>{note}</small>}
      </span>
      {on ? <Tick size={15} /> : end}
    </button>
  );
}

function Local({ m, best, on, spoken, take }: { m: LocalModel; best?: LocalModel; on: boolean; spoken: string; take: () => void }) {
  const [here, trying, comes] = [m.state === "here", m.state === "trying", m.state === "coming"];
  const part = here ? 1 : m.done / m.size;
  // Nobody waits longer than that for a sentence.
  const slow = here && m.secs !== null && m.secs > 3 ? `Slow here: a sentence takes ${m.secs.toFixed(0)} seconds` : "";
  const sign = <Moon tile size={30} rows={8} goal={trying ? writes() : here ? full() : part ? upTo(part) : none} of={trying ? "trying" : part} live={trying} step={0} dark={0.26} />;
  if (comes || trying)
    return (
      <div className="who-row signed" data-in>
        {sign}
        <span>
          <b>{m.name}</b>
          <small>{comes ? `${percent(m)} of ${size(m.size)}` : "Being tried out"}</small>
        </span>
        {comes && <Button onClick={() => api.localStop(m.id)}>Stop</Button>}
      </div>
    );
  return (
    <Take
      on={on && here}
      sign={sign}
      name={m.name}
      note={m.problem ?? (slow || aboutLocal(m, spoken, best))}
      wrong={!!m.problem}
      end={
        !here && (
          <kbd>
            {m.done > 0 ? `${percent(m)} is here` : size(m.size)} <Save size={13} />
          </kbd>
        )
      }
      onClick={take}
    />
  );
}

/** `done`: it is chosen. `connect`: a service that isn't connected yet. */
export function Who({ job, done, connect }: { job: Job; done: () => void; connect: (id: Account) => void }) {
  const { settings } = useStore();
  const local = useLocal();
  const choose = useChoose();
  const [query, setQuery] = useState("");
  const { value, speech, words, able, groups, here, typed, spoken, problems } = useChoices(job, query);
  const [side, setSide] = useState<"here" | "online">(value.provider && value.provider !== "local" ? "online" : "here");
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const take = (model: ModelRef) => {
    choose(job, model);
    done();
  };
  const best = recommended(local, settings.dictation.language);
  const online = !speech || side === "online";
  const services = able.filter((id) => id !== "local");
  const others = servicesFor(kindOf(job)).filter((s) => !able.includes(s.id));

  // Whoever begins to type looks for something.
  useEffect(() => {
    if (!online) return;
    const key = (e: KeyboardEvent) => {
      const on = e.target as HTMLElement;
      if (e.key.length !== 1 || e.key === " " || e.metaKey || e.ctrlKey || e.altKey || on.closest("input, textarea, .pop") || !list.current?.isConnected) return;
      field.current?.focus({ preventScroll: true });
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [online]);

  const lists = (
    <>
      {services.length > 0 && (
        <label className="seeks" data-in>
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
              if (e.key === "Escape" && query) {
                e.stopPropagation();
                setQuery("");
              }
              if (!isEnter(e) || !words) return;
              e.preventDefault();
              list.current?.querySelector<HTMLElement>("button.who-row")?.click();
            }}
          />
        </label>
      )}
      {[...groups].sort((a, b) => Number(b.id === value.provider) - Number(a.id === value.provider)).map(
        ({ id, rows }) =>
          id !== "local" &&
          (rows.length > 0 || problems[id]) && (
            <section key={id}>
              <h3 data-in>
                <Whose id={id} /> {serviceOf(id)?.name}
              </h3>
              {rows.map((r) => (
                <Take key={r.id} on={value.provider === id && value.model === r.id} name={r.name} note={r.note} id={r.id} onClick={() => take({ provider: id, model: r.id })} />
              ))}
              {problems[id] && <p className="nothing">Its other models can’t be listed: {problems[id]}</p>}
            </section>
          ),
      )}
      {typed.length > 0 && (
        <section>
          <h3>By its ID</h3>
          {typed.map((id) => (
            <Take key={id} on={false} name={`“${query.trim()}”`} note={`From ${serviceOf(id)?.name}`} onClick={() => take({ provider: id, model: query.trim() })} />
          ))}
        </section>
      )}
      {job === "meeting_text" && !words && (
        <section>
          <Take on={!value.provider} name="Nobody" note="Meetings are written down, but not summed up" onClick={() => take({ provider: "", model: "" })} />
        </section>
      )}
      {!words && others.length > 0 && (
        <section>
          <h3 data-in>{services.length ? "Connect another" : speech ? "Your voice is sent to one of them" : "Connect one of them"}</h3>
          {/* Whoever has none yet is told what each is good at. */}
          <div className={cx("others", !services.length && "in-full")}>
            {others.map((s) => (
              <button key={s.id} type="button" data-in aria-label={`Connect ${s.name}`} onClick={() => connect(s.id)}>
                <span data-sign={`of-${s.id}`}>
                  <Logo of={s.id} size={28} lit />
                </span>
                <span>
                  <b>{s.name}</b>
                  {!services.length && <small>{s[kindOf(job)]!.few}</small>}
                </span>
                <Plus size={13} />
              </button>
            ))}
          </div>
        </section>
      )}
    </>
  );
  if (!speech)
    return (
      <div ref={list} className="whos">
        {lists}
      </div>
    );
  return (
    <div ref={list} className="whos">
      <div data-in>
        <Switcher
          radio
          even
          className="segments"
          label="Where your speech becomes text"
          value={side}
          set={setSide}
          options={[
            { value: "here", name: `On this ${computer}` },
            { value: "online", name: "Online" },
          ]}
        />
      </div>
      <Fits>
        <AnimatePresence mode="popLayout" initial={false}>
          <motion.div key={side} initial={{ opacity: 0, x: online ? 18 : -18 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, transition: { duration: 0.08 } }} transition={soft}>
            {online ? (
              lists
            ) : (
              <>
                {[...here].sort((a, b) => Number(b === best) - Number(a === best)).map((m) => (
                  <Local key={m.id} m={m} best={best} spoken={spoken} on={value.provider === "local" && value.model === m.id} take={() => take({ provider: "local", model: m.id })} />
                ))}
                <p className="hint">Works offline, and your voice never leaves this {computer}.</p>
              </>
            )}
          </motion.div>
        </AnimatePresence>
      </Fits>
    </div>
  );
}

/** A service gets its key, or somebody signs in. Then it does this step. */
export function Connects({ id, job, done }: { id: Account; job: Job; done: () => void }) {
  return <div className="connects-it">{id === "chatgpt" ? <Plan job={job} done={done} /> : <Key id={id} job={job} done={done} />}</div>;
}
function Plan({ job, done }: { job: Job; done: () => void }) {
  const { status } = useSignIn();
  const give = useGiveOne();
  const ready = status?.access === "ready";
  useEffect(() => {
    if (ready) give("chatgpt", job).then(done, failed);
  }, [ready]);
  return (
    <>
      <p data-in>{status?.access === "plan_off" ? "OpenDictate may not use your plan yet. Sign in once more and allow it." : "It writes with your Plus or Pro plan. There is nothing else to pay, and no key."}</p>
      <div data-in>
        <ContinueWithChatGpt push />
      </div>
    </>
  );
}
function Key({ id, job, done }: { id: Account; job: Job; done: () => void }) {
  const give = useGiveOne();
  const s = serviceOf(id)!;
  const about = s[kindOf(job)]!;
  const k = useKey(id, async (own) => {
    await give(id, job, own);
    // One sees that it works.
    window.setTimeout(done, 520);
  });
  return (
    <div className="entry" onKeyDown={(e) => sends(e, k)}>
      <p data-in>{about.more || about.about}</p>
      <div data-in>
        <KeyField k={k} />
        <button type="button" className={cx("press", k.is === "asks" && "waits")} disabled={!k.can} onClick={() => k.send()}>
          <Swap text={k.is === "asks" ? "Checking…" : k.is ? "It works" : "Connect"} />
        </button>
      </div>
      <div data-in>
        <AboutKey k={k} />
      </div>
    </div>
  );
}

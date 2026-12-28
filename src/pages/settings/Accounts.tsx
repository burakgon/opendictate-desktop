// Who may be asked at all: the services with their keys, the plan somebody signed in with, and the models on this computer. Who of
// them does what is chosen where the work is.

import { AnimatePresence, motion } from "motion/react";
import { useState, type ReactNode } from "react";
import { ContinueWithChatGpt, InBrowser, USAGE_URL, useSignIn } from "../../components/ChatGpt";
import { More, Plus, Trash } from "../../components/icons";
import { Logo } from "../../components/logos";
import { percent } from "../../components/ModelPicker";
import { full, Moon, upTo, writes } from "../../components/Moon";
import { AboutKey, KeyField, sends, useKey } from "../../components/Online";
import { Fits, Swap, Tells } from "../../components/parts";
import { Button, cx, IconButton, MenuItem, MenuLine, Popover } from "../../components/ui";
import { api, type LocalModel, type ModelRef, type Settings } from "../../lib/api";
import { doing, fitModels, size, SPEECH, TEXT, type Job } from "../../lib/catalog";
import { useLocal } from "../../lib/live";
import { quick, soft } from "../../lib/move";
import { computer } from "../../lib/platform";
import { failed, say } from "../../lib/say";
import { SERVICES, type Service } from "../../lib/services";
import { useStore, useUsable } from "../../lib/store";
import { useGive } from "../../lib/writers";
import { nameOf } from "../how/parts";
import type { PageOf } from "./parts";

/** Commands are heard by whoever hears dictations. */
const WORK: Record<Job, string[]> = { dictation: ["dictations", "commands"], meeting_speech: ["meetings"], polish: ["tidying up"], command: ["commands"], meeting_text: ["summaries"] };
/** "Dictations, commands and meetings" */
function listed(jobs: Job[]): string {
  const all = [...new Set(jobs.flatMap((j) => WORK[j]))];
  const text = all.length > 1 ? `${all.slice(0, -1).join(", ")} and ${all[all.length - 1]}` : (all[0] ?? "");
  return text && text[0].toUpperCase() + text.slice(1);
}
const JOBS: Job[] = [...SPEECH, ...TEXT];

// Services ---------------------------------------------------------------------------------------------------------------------------

/** What unfolds below a row. What leaves doesn't hold the place open. */
const Under = ({ children }: { children: ReactNode }) => (
  <motion.div initial={{ opacity: 0, y: -6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, position: "absolute", inset: "0 0 auto", transition: { duration: 0.1 } }} transition={soft}>
    {children}
  </motion.div>
);

/** The key goes in here, right below whom it is for. `anew`: it has one, and gets another one. */
function Entry({ s, anew, close }: { s: Service; anew: boolean; close: () => void }) {
  const { update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const k = useKey(
    s.id,
    (own) => {
      update((all) => {
        all.providers[s.id] = own;
        // Whatever had nobody to do it is done from now on. The rest stays as it was.
        if (!anew) fitModels(all, (m) => m.provider === s.id || usable(m), local);
      });
      close();
      say(s.id === "custom" ? "Your server is saved" : anew ? `The new key for ${s.name} is saved` : `${s.name} is connected`);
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
        <button type="button" className={cx("press", k.is === "asks" && "waits")} disabled={!k.can} onClick={() => k.send()}>
          <Swap text={k.is === "asks" ? "Checking…" : k.is ? "It works" : anew ? "Save" : "Connect"} />
        </button>
      </div>
      <AboutKey k={k} />
    </div>
  );
}

/** What it does at the moment, or what it could do. */
function useDoes() {
  const { settings } = useStore();
  return (s: Service) => {
    const jobs = JOBS.filter((j) => doing(settings, j).provider === s.id);
    return jobs.length ? listed(jobs) : "Connected, not used";
  };
}

function ServiceRow({ s, begins, back }: { s: Service; begins?: boolean; back?: () => void }) {
  const { settings, update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const give = useGive();
  const does = useDoes();
  /** The field for its key is open: for the first one, or for another one. */
  const [asks, setAsks] = useState<"first" | "anew" | null>(begins ? "first" : null);
  const close = () => {
    setAsks(null);
    if (asks === "first") back?.();
  };
  const here = usable({ provider: s.id });
  const own = s.id === "custom";

  const leave = async () => {
    const jobs = JOBS.filter((j) => doing(settings, j).provider === s.id);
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
  /** Not everybody wants to choose it three times. */
  const all = async () => {
    if (s.speech) await give(s.id, "speech");
    if (s.text) await give(s.id, "text");
    say(`${s.name} does all it can do now`);
  };
  return (
    <div className="set service">
      <div className="line-of">
        <Logo of={s.id} size={30} lit={here || !!asks} />
        <div className="says">
          <b>{s.name}</b>
          <span className="p">{here ? <Swap text={does(s)} /> : (s.speech ?? s.text)!.about}</span>
        </div>
        <div className="does">
          {asks ? (
            <Button quiet onClick={close}>
              Cancel
            </Button>
          ) : (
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
                  <MenuItem onClick={() => (close(), all().catch(failed))}>Use it for everything</MenuItem>
                  <MenuLine />
                  <MenuItem onClick={() => (close(), setAsks("anew"))}>{own ? "Change the address…" : "Change the key…"}</MenuItem>
                  <MenuItem onClick={() => (close(), leave())}>{own ? "Disconnect…" : "Remove the key…"}</MenuItem>
                </>
              )}
            </Popover>
          )}
        </div>
      </div>
      <Fits>
        <AnimatePresence initial={false}>
          {asks && (
            <Under key="entry">
              <Entry s={s} anew={asks === "anew"} close={close} />
            </Under>
          )}
        </AnimatePresence>
      </Fits>
    </div>
  );
}

function ChatGptRow({ s }: { s: Service }) {
  const { signIn, status, busy } = useSignIn();
  const does = useDoes();
  const give = useGive();
  const ready = status?.access === "ready";
  const item = (close: () => void, f: () => unknown) => () => {
    close();
    f();
  };
  return (
    <div className="set service">
      <div className="line-of">
        <Logo of="chatgpt" size={30} lit={ready} />
        <div className="says">
          <b>ChatGPT</b>
          <span className="p">
            {status?.access === "plan_off" ? <span className="wrong">OpenDictate may not use your plan. Sign in again and allow it.</span> : ready ? `${does(s)}${status.email ? ` · ${status.email}` : ""}` : s.text!.about}
          </span>
        </div>
        <div className="does">
          {busy ? (
            <InBrowser />
          ) : (
            <>
              {!ready && <ContinueWithChatGpt bare />}
              {(ready || status?.known) && (
                <Popover
                  align="end"
                  button={(props) => (
                    <IconButton aria-haspopup="menu" label="More about ChatGPT" {...props}>
                      <More />
                    </IconButton>
                  )}
                >
                  {(close) => (
                    <>
                      {ready && <MenuItem onClick={item(close, () => give("chatgpt", "text").then(() => say("ChatGPT does all it can do now"), failed))}>Use it for everything</MenuItem>}
                      {ready && <MenuItem onClick={item(close, () => api.openUrl(USAGE_URL))}>Manage usage…</MenuItem>}
                      {status?.known && (
                        <>
                          {ready && <MenuLine />}
                          {status.others.map((o) => (
                            <MenuItem key={o.id} onClick={item(close, () => signIn(o.id))}>
                              {o.email || "Another account, without an address"}
                            </MenuItem>
                          ))}
                          <MenuItem onClick={item(close, () => signIn("new"))}>Another account…</MenuItem>
                        </>
                      )}
                      {ready && (
                        <>
                          <MenuLine />
                          <MenuItem onClick={item(close, async () => say((await api.chatgptSignOut()) ? "Signed out" : "Signed out here. OpenAI could not be reached to confirm it."))}>Sign out</MenuItem>
                        </>
                      )}
                    </>
                  )}
                </Popover>
              )}
            </>
          )}
        </div>
      </div>
      {status?.unsaved && (
        <p className="wrong inside">This could not be saved; the disk may be full. OpenDictate keeps trying. {ready ? "If you quit before it succeeds, you have to sign in again." : "Wait until this message is gone before you quit."}</p>
      )}
    </div>
  );
}

/** Those that are connected. The others are small, and one click away. */
function Services() {
  const usable = useUsable();
  const { status, busy } = useSignIn();
  const [asked, setAsked] = useState<string | null>(null);
  const none = !SERVICES.some((s) => usable({ provider: s.id }));
  const ready = (s: Service) => (s.id === "chatgpt" ? status?.access === "ready" || !!status?.known || busy || none : usable({ provider: s.id }));
  const first = SERVICES.filter((s) => ready(s) || s.id === asked);
  const others = SERVICES.filter((s) => !first.includes(s));
  return (
    <Fits>
      <AnimatePresence initial={false}>
        {first.map((s) => (
          <motion.div key={s.id} className="set-of" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, position: "absolute", inset: "0 0 auto", transition: { duration: 0.08 } }} transition={soft}>
            {s.id === "chatgpt" ? <ChatGptRow s={s} /> : <ServiceRow s={s} begins={s.id === asked} back={() => setAsked(null)} />}
          </motion.div>
        ))}
      </AnimatePresence>
      {!!others.length && (
        <div className="others">
          <h3>{others.some((s) => s.id === "chatgpt") ? "Connect another" : "With an API key"}</h3>
          {others.map((s) => (
            <motion.button layout="position" key={s.id} type="button" aria-label={`Connect ${s.name}`} initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={quick} onClick={() => setAsked(s.id)}>
              <Logo of={s.id} size={30} lit />
              <span>
                <b>{s.name}</b>
                <small>{(s.speech ?? s.text)!.few}</small>
              </span>
              <Plus size={14} />
            </motion.button>
          ))}
        </div>
      )}
    </Fits>
  );
}

// On this computer -------------------------------------------------------------------------------------------------------------------

const isHere = (m: LocalModel) => m.state !== "missing" || m.done > 0;
function Downloaded({ m }: { m: LocalModel }) {
  const { settings } = useStore();
  const speech = m.kind === "speech";
  const comes = m.state === "coming";
  const jobs = SPEECH.filter((j) => doing(settings, j).provider === "local" && (!speech || doing(settings, j).model === m.id)).filter((j) => speech || j === "meeting_speech");
  const part = m.state === "here" ? 1 : m.done / m.size;
  const remove = async () => {
    const left = !jobs.length ? "It can be downloaded again." : speech ? `${listed(jobs)} will need another model.` : "Without it, the voices in meetings can’t be told apart.";
    if (await api.confirm(`Delete ${m.name}?`, left, "Delete")) api.localDelete(m.id).catch(failed);
  };
  return (
    <div className="set" title={`By ${m.by}, ${m.licence}`}>
      <div className="line-of">
        <Moon tile size={30} rows={8} goal={m.state === "here" ? full() : m.state === "trying" ? writes() : upTo(part)} of={part} live={m.state === "trying"} step={0} />
        <div className="says">
          <b>{speech ? m.name : "Tells voices apart"}</b>
          <span className="p">{comes ? `${percent(m)} of ${size(m.size)}` : `${size(m.size)} · ${jobs.length ? listed(jobs) : "Not used"}`}</span>
        </div>
        <div className="does">
          {comes ? (
            <Button onClick={() => api.localStop(m.id)}>Stop</Button>
          ) : (
            m.state !== "trying" && (
              <Tells text={`Delete from this ${computer}`} at="end">
                <IconButton label={`Delete ${m.name}`} onClick={remove}>
                  <Trash />
                </IconButton>
              </Tells>
            )
          )}
        </div>
      </div>
    </div>
  );
}
function OnThis() {
  const local = useLocal();
  return local.models.filter(isHere).map((m) => <Downloaded key={m.id} m={m} />);
}

export const Accounts: PageOf = {
  tab: "accounts",
  cards: [
    { title: "Services", rows: { services: { title: "Accounts and keys", below: () => <Services />, words: "account api key provider chatgpt openrouter openai groq mistral gemini anthropic claude own server ollama lm studio sign in sign out" } } },
    { title: `On this ${computer}`, rows: { here: { title: "Downloaded models", when: ({ local }) => local.models.some(isHere), below: () => <OnThis />, words: "download delete storage space whisper parakeet offline local" } } },
  ],
};

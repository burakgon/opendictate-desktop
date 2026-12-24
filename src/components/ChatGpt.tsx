import { openUrl } from "@tauri-apps/plugin-opener";
import { useState } from "react";
import { api, errorText, type Settings } from "../lib/api";
import { useChatGpt } from "../lib/live";
import { useStore } from "../lib/store";
import { OpenAi } from "./icons";
import { Button, Check, Dialog, Link, MenuItem, MenuLine, Popover, cx, useSay } from "./ui";

export const USAGE_URL = "https://chatgpt.com/settings/usage";

/** Quick enough for every sentence, and the one for texts that have to be right. */
const FAST = "gpt-6-luna";
const GOOD = "gpt-6.2-sol";

/** Signs in through the browser. `busy` while the user is there. */
export function useSignIn() {
  const status = useChatGpt();
  const say = useSay();
  const signIn = async (account?: string) => {
    try {
      await api.chatgptSignIn(account);
      return true;
    } catch (e) {
      const text = errorText(e);
      if (!/cancel/i.test(text)) say(text, true);
      return false;
    }
  };
  return { signIn, busy: !!status?.signing_in, status };
}

/** What the user does next is in the browser. */
export function InBrowser() {
  return (
    <>
      <span className="text-ink-2">Go on in your browser.</span>
      <Link onClick={() => api.chatgptCancel()}>Cancel</Link>
    </>
  );
}

/** The button OpenAI asks apps to use. */
export function ContinueWithChatGpt({ className }: { className?: string }) {
  const { signIn, busy } = useSignIn();
  return (
    <span className={cx("inline-flex items-center gap-3", className)}>
      <button
        type="button"
        disabled={busy}
        onClick={() => signIn()}
        className="inline-flex h-9 items-center gap-2.5 rounded-md bg-ink px-4 font-medium text-paper active:opacity-85 disabled:opacity-55"
      >
        <OpenAi size={17} />
        Continue with ChatGPT
      </button>
      {busy && <InBrowser />}
    </span>
  );
}

/** Changes to an account that was used before, or to a new one. */
export function AnotherAccount() {
  const { signIn, busy, status } = useSignIn();
  if (busy || !status?.known) return null;
  if (!status.others.length) return <Link onClick={() => signIn("new")}>Another account</Link>;
  return (
    <Popover button={(props) => <Link {...props}>Another account</Link>}>
      {(close) => {
        const choose = (account: string) => {
          close();
          signIn(account);
        };
        return (
          <div className="min-w-48 p-1">
            {status.others.map((o) => (
              <MenuItem key={o.id} onClick={() => choose(o.id)}>
                {o.email || "Without an address"}
              </MenuItem>
            ))}
            <MenuLine />
            <MenuItem onClick={() => choose("new")}>A new one</MenuItem>
          </div>
        );
      }}
    </Popover>
  );
}

/** Next to every choice of a model that runs on the plan. */
export function UsingPlan() {
  return (
    <span className="inline-flex items-center gap-1.5 text-small text-ink-2">
      <OpenAi size={13} />
      Using ChatGPT plan.
      <Link onClick={() => openUrl(USAGE_URL)}>Manage usage</Link>
    </span>
  );
}

type Job = "polish" | "command" | "meetings";
const JOBS: { job: Job; name: string; hint: string }[] = [
  { job: "polish", name: "Cleaning up what you dictate", hint: "GPT-6 Luna, because it has to be quick" },
  { job: "command", name: "Voice commands and quick actions", hint: "GPT-6 Luna" },
  { job: "meetings", name: "Meeting summaries and questions", hint: "GPT-6.2 Sol" },
];

/** Lets ChatGPT do these jobs. */
export function letChatGpt(jobs: Job[] = JOBS.map((j) => j.job)) {
  return (s: Settings) => {
    if (jobs.includes("polish")) s.dictation.polish_model = { provider: "chatgpt", model: FAST };
    if (jobs.includes("command")) s.command.llm = { provider: "chatgpt", model: FAST };
    if (jobs.includes("meetings")) s.meetings.llm = { provider: "chatgpt", model: GOOD };
  };
}

/** Shown once, after the first sign-in with a plan. */
export function Welcome() {
  const status = useChatGpt();
  const { update } = useStore();
  const [jobs, setJobs] = useState<Job[]>(["polish", "command", "meetings"]);
  if (!status || status.access !== "ready" || status.welcomed) return null;
  const done = () => {
    update(letChatGpt(jobs));
    api.chatgptWelcomed();
  };
  return (
    <Dialog
      title="You’re using your ChatGPT plan"
      onClose={done}
      actions={
        <Button primary data-start onClick={done}>
          Got it
        </Button>
      }
    >
      <p>
        Eligible requests in OpenDictate now use your ChatGPT plan instead of an API key. You can see and limit that in ChatGPT under{" "}
        <Link onClick={() => openUrl(USAGE_URL)}>Usage</Link>.
      </p>
      <p className="mb-1 mt-3 text-ink-2">Use it for</p>
      {JOBS.map((j) => (
        <Check key={j.job} checked={jobs.includes(j.job)} hint={j.hint} onChange={(on) => setJobs((l) => (on ? [...l, j.job] : l.filter((x) => x !== j.job)))}>
          {j.name}
        </Check>
      ))}
      <p className="mt-3 text-small text-ink-2">Turning speech into text isn’t part of the plan. That still goes through the provider you chose for it.</p>
    </Dialog>
  );
}

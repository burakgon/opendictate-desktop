import { useState } from "react";
import { api, errorText, type Settings } from "../lib/api";
import { useChatGpt } from "../lib/live";
import { say } from "../lib/say";
import { useStore } from "../lib/store";
import { Toggle } from "./controls";
import { Mark } from "./logos";
import { Swap } from "./parts";
import { Button, cx, Dialog, Link } from "./ui";

export const USAGE_URL = "https://chatgpt.com/settings/usage";

/** Quick enough for every sentence, and the one for texts that have to be right. */
const FAST = "gpt-6-luna";
const GOOD = "gpt-6.2-sol";

/** Signs in through the browser. `busy` while the user is there. */
export function useSignIn() {
  const status = useChatGpt();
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
    <span className="in-browser">
      Go on in your browser <Link onClick={() => api.chatgptCancel()}>Cancel</Link>
    </span>
  );
}

/** The button OpenAI asks apps to use. `push`: it is what the page is about. `text`: it is one of
 *  several ways. `bare`: the mark is beside it already. */
export function ContinueWithChatGpt({ push, text, bare }: { push?: boolean; text?: boolean; bare?: boolean }) {
  const { signIn, busy } = useSignIn();
  return (
    <button type="button" className={cx(push ? "push" : text ? "text-button" : "press", "with-mark", busy && "waits")} onClick={() => !busy && signIn()}>
      {!bare && <Mark of="chatgpt" size={push ? 17 : 15} />}
      <Swap text={busy ? "Waiting for your browser…" : "Continue with ChatGPT"} />
    </button>
  );
}

/** Next to every choice of a model that runs on the plan. */
export function UsingPlan() {
  return (
    <span className="using">
      <Mark of="chatgpt" size={13} />
      Using ChatGPT plan
      <Link onClick={() => api.openUrl(USAGE_URL)}>Manage usage</Link>
    </span>
  );
}

type Job = "polish" | "command" | "meetings";
const JOBS: { job: Job; name: string; hint: string }[] = [
  { job: "polish", name: "Tidying up what you dictate", hint: "GPT-6 Luna, because it has to be quick" },
  { job: "command", name: "Commands and quick actions", hint: "GPT-6 Luna" },
  { job: "meetings", name: "Meeting summaries and questions", hint: "GPT-6.2 Sol" },
];

/** Lets ChatGPT do these jobs. Whoever wants it to tidy up gets that. */
export function letChatGpt(jobs: Job[] = JOBS.map((j) => j.job)) {
  return (s: Settings) => {
    if (jobs.includes("polish")) {
      s.dictation.polish = true;
      s.dictation.polish_model = { provider: "chatgpt", model: FAST };
    }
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
        Eligible requests in OpenDictate now use your ChatGPT plan instead of an API key. You can see and limit that in ChatGPT under <Link onClick={() => api.openUrl(USAGE_URL)}>Usage</Link>.
      </p>
      <div className="card">
        {JOBS.map((j) => (
          <Toggle key={j.job} name={j.name} hint={j.hint} on={jobs.includes(j.job)} set={(on) => setJobs((l) => (on ? [...l, j.job] : l.filter((x) => x !== j.job)))} />
        ))}
      </div>
      <p className="hint">Turning speech into text isn’t part of the plan. That is still done where you chose.</p>
    </Dialog>
  );
}

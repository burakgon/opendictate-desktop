import { openUrl } from "@tauri-apps/plugin-opener";
import { useState } from "react";
import { AnotherAccount, ContinueWithChatGpt, InBrowser, USAGE_URL, letChatGpt } from "../../components/ChatGpt";
import { ModelPicker } from "../../components/ModelPicker";
import { Button, Heading, Link, Notice, Secret, Setting, Text, cx, useSay } from "../../components/ui";
import { api, errorText, type ProviderId, type ProviderInfo } from "../../lib/api";
import { useChatGpt } from "../../lib/live";
import { useStore } from "../../lib/store";

const ABOUT: Partial<Record<ProviderId, string>> = {
  openrouter: "One key for nearly all models, for speech and for text.",
  openai: "Speech and text. Billed separately from a ChatGPT subscription.",
  groq: "Very quick Whisper for speech, and open models for text.",
  mistral: "Speech and text.",
  gemini: "Text.",
  anthropic: "Text.",
  custom: "Your own server, or a local one: speaches, LocalAI, whisper.cpp, Ollama, LM Studio, vLLM.",
};

function NotSaved({ signedIn }: { signedIn?: boolean }) {
  return (
    <Notice className="basis-full">
      This could not be saved; the disk may be full. OpenDictate keeps trying. {signedIn ? "If you quit before it succeeds, you have to sign in again." : "Wait until this message is gone before you quit."}
    </Notice>
  );
}

function ChatGptAccount() {
  const status = useChatGpt();
  const { settings, update } = useStore();
  const say = useSay();
  const inUse = [settings.dictation.polish_model, settings.command.llm, settings.meetings.llm].filter((m) => m.provider === "chatgpt").length;
  if (!status) return null;
  if (status.access === "ready") {
    return (
      <Setting name="ChatGPT" hint="Cleaning up, commands and summaries can run on your plan, without an API key. Turning speech into text can’t.">
        <span>Signed in{status.email && <> as {status.email}</>}</span>
        <Button onClick={() => openUrl(USAGE_URL)}>Manage usage</Button>
        {inUse < 3 && <Button onClick={() => update(letChatGpt())}>Use it for all texts</Button>}
        {status.signing_in ? (
          <InBrowser />
        ) : (
          <>
            <AnotherAccount />
            <Link
              onClick={async () => {
                const confirmed = await api.chatgptSignOut();
                say(confirmed ? "Signed out" : "Signed out here. OpenAI could not be reached to confirm it.");
              }}
            >
              Sign out
            </Link>
          </>
        )}
        {status.unsaved && <NotSaved signedIn />}
      </Setting>
    );
  }
  return (
    <Setting
      name="ChatGPT"
      hint={
        status.access === "plan_off"
          ? "You are signed in, but OpenDictate may not use your plan. Sign in again and allow it."
          : "Use your ChatGPT plan for cleaning up, commands and meeting summaries, with the usage that is included in it. Turning speech into text needs a key all the same."
      }
    >
      <ContinueWithChatGpt />
      <AnotherAccount />
      {status.unsaved && <NotSaved />}
    </Setting>
  );
}

function Account({ info }: { info: ProviderInfo }) {
  const { settings, update } = useStore();
  const own = settings.providers[info.id];
  const [state, setState] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const there = info.needs_key ? own.api_key.trim().length > 0 : own.base_url.trim().length > 0;

  const check = async () => {
    setBusy(true);
    setState(null);
    try {
      await api.testProvider(info.id, own.api_key, own.base_url);
      setState({ ok: true, text: "It works." });
    } catch (e) {
      setState({ ok: false, text: errorText(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div id={`account-${info.id}`}>
      <Setting
        name={info.id === "custom" ? "Own server" : info.name}
        hint={
          <>
            {ABOUT[info.id]} {info.key_url && !there && <Link onClick={() => openUrl(info.key_url)}>Get a key</Link>}
            {state && <span className={cx("block", !state.ok && "text-amber")}>{state.text}</span>}
          </>
        }
      >
        <div className="flex w-full max-w-[560px] gap-2">
          {info.id === "custom" && (
            <Text
              className="font-mono text-small"
              aria-label="Address"
              value={own.base_url}
              placeholder={info.base_url}
              onChange={(e) => {
                setState(null);
                update((s) => void (s.providers[info.id].base_url = e.target.value));
              }}
            />
          )}
          <Secret
            label={`Key for ${info.name}`}
            value={own.api_key}
            placeholder={info.id === "custom" ? "Key, if it needs one" : `Key${info.key_hint ? `, ${info.key_hint}` : ""}`}
            onChange={(v) => {
              setState(null);
              update((s) => void (s.providers[info.id].api_key = v));
            }}
          />
          <Button disabled={!there} busy={busy} onClick={check}>
            Check
          </Button>
        </div>
      </Setting>
    </div>
  );
}

export function ModelSettings() {
  const { settings, update, providers } = useStore();
  const { dictation: d, command: c, meetings: m } = settings;
  return (
    <>
      <Heading className="mb-1">Speech to text</Heading>
      <Setting name="Dictation">
        <ModelPicker job="dictation" value={d.stt} onChange={(v) => update((s) => void (s.dictation.stt = v))} />
      </Setting>
      <Setting name="Meetings">
        <ModelPicker job="meeting_speech" value={m.stt} onChange={(v) => update((s) => void (s.meetings.stt = v))} />
      </Setting>

      <Heading className="mb-1 mt-7">Text</Heading>
      <Setting name="Clean-up" hint={d.polish ? undefined : "Turned off under Dictation."}>
        <ModelPicker job="polish" value={d.polish_model} onChange={(v) => update((s) => void (s.dictation.polish_model = v))} />
      </Setting>
      <Setting name="Commands">
        <ModelPicker job="command" value={c.llm} onChange={(v) => update((s) => void (s.command.llm = v))} />
      </Setting>
      <Setting name="Summaries">
        <ModelPicker job="meeting_text" value={m.llm} onChange={(v) => update((s) => void (s.meetings.llm = v))} />
      </Setting>

      <Heading className="mb-1 mt-7">Accounts</Heading>
      <Setting hint="Keys are kept on this computer and only sent to the provider they belong to." />
      <ChatGptAccount />
      {providers.filter((p) => p.id !== "chatgpt").map((p) => (
        <Account key={p.id} info={p} />
      ))}
    </>
  );
}

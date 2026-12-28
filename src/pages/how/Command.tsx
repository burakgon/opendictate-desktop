// A command: what is selected is read, and what is asked for is done with it.

import { Pick, Slide } from "../../components/controls";
import { Mic, Quote, Right } from "../../components/icons";
import { useDefaultPrompts, type SelectionMethod } from "../../lib/api";
import { sayKey } from "../../lib/keys";
import { useNav } from "../../lib/nav";
import { isLinux } from "../../lib/platform";
import { shares } from "../settings/Keys";
import { Instructions, useWorld } from "../settings/parts";
import { Starts } from "./Dictate";
import type { Way } from "./parts";

function Texts() {
  const { settings, update } = useWorld();
  const defaults = useDefaultPrompts();
  const c = settings.command;
  return (
    <>
      <p className="above">When something is selected</p>
      <Instructions label="Instructions when something is selected" value={c.prompt_selection} original={defaults?.selection ?? ""} onChange={(v) => update((s) => void (s.command.prompt_selection = v))} />
      <p className="above">When nothing is selected</p>
      <Instructions label="Instructions when nothing is selected" value={c.prompt_generate} original={defaults?.generate ?? ""} onChange={(v) => update((s) => void (s.command.prompt_generate = v))} />
    </>
  );
}

/** What hears dictations hears commands. */
function AsThere() {
  const { go } = useNav();
  return (
    <button type="button" className="line-of turn leads-on" onClick={() => go({ page: "home", how: {} })}>
      <span className="says">
        <b>Microphone, language and model</b>
      </span>
      <span className="by-them">
        <span>As in dictation</span>
      </span>
      <Right size={13} />
    </button>
  );
}

const READING: { value: SelectionMethod; name: string; note: string }[] = [
  { value: "copy", name: "Copy it for a moment", note: "Reliable. What you had copied is put back." },
  ...(isLinux ? [{ value: "primary" as const, name: "Read the primary selection", note: "Without pressing keys, but it may be an old one." }] : []),
  { value: "none", name: "Leave it alone", note: "Commands always write something new then." },
];

export const Command: Way = {
  of: "commands",
  title: "How a command is done",
  steps: [
    {
      id: "hears",
      does: ({ settings: s }) => (s.command.enabled ? "Hears you" : "Commands"),
      title: "Hears you",
      sign: <Mic size={15} />,
      says: ({ settings: s }) => (!s.command.enabled ? "are switched off" : `while you ${shares(s) || s.hotkeys.command_mode !== "toggle" ? "hold" : "use"} ${sayKey(shares(s) ? s.hotkeys.dictate : s.hotkeys.command)}`),
      cards: [
        {
          rows: {
            start: { name: ({ settings: s }) => (s.command.enabled ? "Starts with" : "Commands are switched off"), title: "Key for commands", control: () => <Starts of="commands" />, words: "hotkey shortcut key" },
            rest: { below: () => <AsThere /> },
          },
        },
      ],
    },
    {
      id: "reads",
      does: "Reads",
      sign: <Quote size={15} />,
      says: ({ settings: s }) => (s.command.selection_method === "none" ? "nothing, and writes something new" : "what you selected"),
      cards: [
        {
          rows: {
            selected: {
              name: "Selected text",
              why: ({ settings: s }) => READING.find((r) => r.value === s.command.selection_method)?.note ?? "",
              control: ({ settings: s, update }) => <Pick label="Selected text" value={s.command.selection_method} set={(v) => update((s) => void (s.command.selection_method = v))} options={READING.map(({ value, name }) => ({ value, name }))} />,
              words: "selection copy clipboard primary",
              options: READING.map((r) => r.name),
            },
          },
        },
      ],
    },
    {
      id: "does",
      does: "Does what you ask",
      job: "command",
      called: "Model",
      cards: [
        {
          rows: {
            creativity: {
              name: "Creativity",
              why: "How freely commands are written.",
              // The others do not let anybody choose it.
              when: ({ settings: s }) => !["chatgpt", "anthropic"].includes(s.command.llm.provider),
              control: ({ settings: s, update }) => <Slide label="Creativity" value={s.command.temperature} min={0} max={1.2} step={0.1} shown={s.command.temperature.toFixed(1)} set={(v) => update((s) => void (s.command.temperature = v))} />,
              words: "temperature",
            },
            askText: { name: "Instructions for commands", fold: true, below: () => <Texts />, words: "prompt" },
          },
        },
      ],
    },
  ],
};

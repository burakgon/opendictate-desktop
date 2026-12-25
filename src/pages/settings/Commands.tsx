import { Fragment } from "react";
import { Pick, Slide, Text } from "../../components/ui";
import { useDefaultPrompts, type SelectionMethod } from "../../lib/api";
import { isLinux, isMac, trayName } from "../../lib/platform";
import { shares } from "./Shortcuts";
import { Code, Instructions, Pairs, useWorld, type PageOf } from "./parts";

function Texts() {
  const { settings, update } = useWorld();
  const defaults = useDefaultPrompts();
  const c = settings.command;
  return (
    <>
      <p className="over">When something is selected</p>
      <Instructions label="Instructions when something is selected" value={c.prompt_selection} original={defaults?.selection ?? ""} onChange={(v) => update((s) => void (s.command.prompt_selection = v))} />
      <p className="over">When nothing is selected</p>
      <Instructions label="Instructions when nothing is selected" value={c.prompt_generate} original={defaults?.generate ?? ""} onChange={(v) => update((s) => void (s.command.prompt_generate = v))} />
    </>
  );
}

const READING: { value: SelectionMethod; label: string; note: string }[] = [
  { value: "copy", label: "Copy it for a moment", note: "Reliable; your clipboard is put back" },
  ...(isLinux ? [{ value: "primary" as const, label: "Read the primary selection", note: "Without pressing keys, but it may be an old one" }] : []),
  { value: "none", label: "Leave it alone", note: "Commands always write something new" },
];

export const Commands: PageOf = {
  tab: "commands",
  name: "Commands",
  state: ({ settings: s }) => (!s.command.enabled ? "Off" : !s.command.llm.provider ? "No model chosen" : `${shares(s) ? "Same key" : "Own shortcut"}, ${s.command.quick_actions.length} quick actions`),
  lead: "Select a text in any app and say what should happen to it: “Make this friendlier”, “Translate to Spanish”. With nothing selected, something new is written: “Tell them I’ll be ten minutes late”.",
  cards: [
    {
      title: "Quick actions",
      hint: ({ settings: s }) => (s.general.show_tray_icon ? `What you ask for often, in the ${trayName} under “Apply to Selection”.` : "What you ask for often, for other apps and scripts to start."),
      rows: {
        actions: {
          title: "Quick actions",
          below: ({ settings: s, update }) => (
            <Pairs
              list={s.command.quick_actions}
              get={(a) => [a.name, a.prompt]}
              set={(i, which, v) => update((s) => void (s.command.quick_actions[i][which ? "prompt" : "name"] = v))}
              names={["Name", "What should happen to the text?"]}
              add="Add an action"
              onAdd={() => update((s) => void s.command.quick_actions.push({ id: `own-${Date.now().toString(36).slice(-4)}`, name: "", prompt: "", icon: "" }))}
              onRemove={(i) => update((s) => void s.command.quick_actions.splice(i, 1))}
            />
          ),
          words: "quick actions grammar formal shorter translate prompt",
        },
      },
    },
    {
      rows: {
        word: {
          name: "Command word",
          when: ({ settings: s }) => s.command.enabled,
          hint: ({ settings: s }) => `A dictation that begins with it is a command: “${s.command.trigger_word.trim() || "Jarvis"}, make this formal”.`,
          control: ({ settings: s, update }) => <Text value={s.command.trigger_word} placeholder="None" aria-label="Command word" onChange={(e) => update((s) => void (s.command.trigger_word = e.target.value))} />,
          words: "trigger wake jarvis",
        },
        selected: {
          name: "Reading the selected text",
          hint: ({ settings: s }) => `${READING.find((r) => r.value === s.command.selection_method)?.note ?? ""}.`,
          control: ({ settings: s, update }) => <Pick label="Reading the selected text" value={s.command.selection_method} onChange={(v) => update((s) => void (s.command.selection_method = v))} options={READING} />,
          words: "selection copy clipboard primary",
          options: READING.map((r) => r.label),
        },
      },
    },
  ],
  rare: {
    askText: { name: "Instructions for the model", fold: true, below: () => <Texts />, words: "prompt" },
    creativity: {
      name: "Creativity",
      hint: "How freely commands are written.",
      // The others do not let anybody choose it.
      when: ({ settings: s }) => !["chatgpt", "anthropic"].includes(s.command.llm.provider),
      control: ({ settings: s, update }) => (
        <Slide label="Creativity" value={s.command.temperature} min={0} max={1.2} step={0.1} shown={s.command.temperature.toFixed(1)} onChange={(v) => update((s) => void (s.command.temperature = v))} />
      ),
      words: "temperature",
    },
    actionsElsewhere: {
      name: "Quick actions from other apps",
      hint: ({ settings: s }) => (
        <>
          {isMac ? "For Shortcuts, Raycast or a script:" : "For your desktop’s own shortcuts or a script:"}{" "}
          {s.command.quick_actions.map((a, i) => (
            <Fragment key={a.id}>
              {i > 0 && ", "}
              {a.name || "Untitled"} <Code>{`${isMac ? "opendictate://action/" : "opendictate action "}${a.id}`}</Code>
            </Fragment>
          ))}
        </>
      ),
      when: ({ settings: s }) => s.command.quick_actions.length > 0,
      words: "automation script url raycast command line cli",
    },
  },
};

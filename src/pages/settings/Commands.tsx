import { useState } from "react";
import { HotkeyRecorder } from "../../components/HotkeyRecorder";
import { Close } from "../../components/icons";
import { ModelLine } from "../../components/ModelPicker";
import { Area, Button, Check, Choice, Heading, IconButton, Link, Select, Setting, Slider, Text } from "../../components/ui";
import { useDefaultPrompts, type QuickAction, type Reasoning, type SelectionMethod } from "../../lib/api";
import { isCopilotKey, sameAccelerator } from "../../lib/keys";
import { isMac, trayName } from "../../lib/platform";
import { useStore } from "../../lib/store";
import { MODES } from "./Dictation";

export function CommandSettings() {
  const { settings, update, system } = useStore();
  const defaults = useDefaultPrompts();
  const [prompts, setPrompts] = useState(false);
  const { command: c, hotkeys: h } = settings;
  const os = system?.environment.os;
  const shared = sameAccelerator(h.dictate, h.command);
  // What the models of the others make of these, nobody but them decides.
  const thinks = [c.llm, settings.dictation.polish_model].some((m) => ["chatgpt", "openrouter", "openai"].includes(m.provider));
  const varies = !["chatgpt", "anthropic"].includes(c.llm.provider);
  const action = (i: number, f: (a: QuickAction) => void) => update((s) => f(s.command.quick_actions[i]));

  return (
    <>
      <Setting
        name="Voice commands"
        hint="Select a text in any app and say what should happen to it: “Make this friendlier”, “Translate to Spanish”, “Turn this into a list”. With nothing selected, something new is written: “Tell them I’ll be ten minutes late”."
      >
        <Check checked={c.enabled} onChange={(v) => update((s) => void (s.command.enabled = v))}>
          Change and write texts by voice
        </Check>
      </Setting>
      {c.enabled && (
        <>
          <Setting
            name="Shortcut"
            hint={
              shared
                ? isCopilotKey(h.command)
                  ? "The same key as for dictating: double-tap it, speak, and tap once more."
                  : "The same key as for dictating: hold it while you speak, or double-tap it and tap once more when you are done."
                : "With the same key as for dictating, a tap dictates and holding it gives a command."
            }
          >
            <HotkeyRecorder value={h.command} os={os} onChange={(v) => update((s) => void (s.hotkeys.command = v))} />
            {!shared && <Select label="How the shortcut works" value={h.command_mode} onChange={(v) => update((s) => void (s.hotkeys.command_mode = v))} options={MODES} />}
          </Setting>
          {(shared || h.command_mode === "hybrid" || h.dictate_mode === "hybrid") && (
            <Setting name="Held down after">
              <Slider label="Held down after" value={h.hold_threshold_ms} min={200} max={800} step={25} shown={`${h.hold_threshold_ms} ms`} onChange={(v) => update((s) => void (s.hotkeys.hold_threshold_ms = v))} />
            </Setting>
          )}
          <Setting name="Command word" hint="A dictation that begins with this word is a command: “Jarvis, make this formal”.">
            <Text className="!w-48" value={c.trigger_word} placeholder="None" aria-label="Command word" onChange={(e) => update((s) => void (s.command.trigger_word = e.target.value))} />
          </Setting>
          <Setting name="Selected text">
            <Choice<SelectionMethod>
              value={c.selection_method}
              onChange={(v) => update((s) => void (s.command.selection_method = v))}
              options={[
                { value: "copy", label: "Copy it for a moment", hint: "Reliable; your clipboard is put back" },
                ...(os === "linux" ? [{ value: "primary" as SelectionMethod, label: "Read the primary selection", hint: "Without pressing keys, but it may be an old one" }] : []),
                { value: "none", label: "Leave it alone", hint: "Commands always write something new" },
              ]}
            />
          </Setting>
          <Setting name="Model">
            <ModelLine job="command" value={c.llm} />
          </Setting>
          {thinks && (
            <Setting name="Thinking" hint={c.reasoning === "off" ? undefined : "Better with tricky requests, but slower."}>
              <Select<Reasoning>
                label="Thinking"
                className="w-72"
                value={c.reasoning}
                onChange={(v) => update((s) => void (s.command.reasoning = v))}
                options={[
                  { value: "off", label: "Answer at once" },
                  { value: "low", label: "Think a little" },
                  { value: "default", label: "Whatever the model does by itself" },
                ]}
              />
            </Setting>
          )}
          {varies && (
            <Setting name="Creativity">
              <Slider label="Creativity" value={c.temperature} min={0} max={1.2} step={0.1} shown={c.temperature.toFixed(1)} onChange={(v) => update((s) => void (s.command.temperature = v))} />
            </Setting>
          )}
          <Setting hint={(c.prompt_selection || c.prompt_generate) && prompts ? <Link onClick={() => update((s) => void ((s.command.prompt_selection = ""), (s.command.prompt_generate = "")))}>Back to the original</Link> : undefined}>
            <Link onClick={() => setPrompts(!prompts)}>{prompts ? "Hide the instructions" : "Change the instructions for the model"}</Link>
            {prompts && (
              <div className="w-full">
                <p className="mb-1 mt-2 text-ink-2">When something is selected</p>
                <Area minRows={6} aria-label="Instructions when something is selected" className="font-mono text-small" value={c.prompt_selection || defaults?.selection || ""} onChange={(e) => update((s) => void (s.command.prompt_selection = e.target.value))} />
                <p className="mb-1 mt-3 text-ink-2">When nothing is selected</p>
                <Area minRows={5} aria-label="Instructions when nothing is selected" className="font-mono text-small" value={c.prompt_generate || defaults?.generate || ""} onChange={(e) => update((s) => void (s.command.prompt_generate = e.target.value))} />
              </div>
            )}
          </Setting>
        </>
      )}

      <Heading className="mb-1 mt-8">Quick actions</Heading>
      <Setting
        hint={
          <>
            What you ask for often, for the text you have selected:{" "}
            {settings.general.show_tray_icon ? `in the ${trayName} under “Apply to Selection”, or ` : ""}with{" "}
            <code className="selectable font-mono">{isMac ? "opendictate://action/" : "opendictate action "}…</code> and the short name on the right.
          </>
        }
      />
      <Setting>
        <div className="flex w-full flex-col items-start gap-2">
          {c.quick_actions.map((a, i) => (
            <div key={a.id} className="flex w-full items-center gap-2">
              <Text className="!w-40 shrink-0" value={a.name} aria-label="Name" onChange={(e) => action(i, (x) => void (x.name = e.target.value))} />
              <Text value={a.prompt} placeholder="What should happen to the text?" aria-label="Instruction" onChange={(e) => action(i, (x) => void (x.prompt = e.target.value))} />
              <code className="selectable w-24 shrink-0 truncate font-mono text-small text-ink-2" title={a.id}>
                {a.id}
              </code>
              <IconButton label="Remove" onClick={() => update((s) => void s.command.quick_actions.splice(i, 1))}>
                <Close size={14} />
              </IconButton>
            </div>
          ))}
          <Button onClick={() => update((s) => void s.command.quick_actions.push({ id: `own-${Date.now().toString(36).slice(-4)}`, name: "", prompt: "", icon: "" }))}>Add</Button>
        </div>
      </Setting>
    </>
  );
}

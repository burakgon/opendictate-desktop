import { AnimatePresence, motion } from "motion/react";
import { Fragment, useEffect, useRef, useState } from "react";
import { Pairs, Pick, Segments, Slide } from "../../components/controls";
import { HotkeyRecorder } from "../../components/HotkeyRecorder";
import { full, Moon, none, shines } from "../../components/Moon";
import { Keys, Text } from "../../components/ui";
import { useDefaultPrompts, type HotkeyMode, type SelectionMethod } from "../../lib/api";
import { isCopilotKey } from "../../lib/keys";
import { hazy, quick } from "../../lib/move";
import { useNav } from "../../lib/nav";
import { blue } from "../../lib/people";
import { isLinux, isMac, trayName } from "../../lib/platform";
import { calm } from "../../lib/tick";
import { ownKeys, shares } from "./Dictation";
import { Code, Instructions, useWorld, type PageOf } from "./parts";

const ASKS = [
  { say: "“Make this friendlier”", was: "Send me the ten rows today.", now: "Could you send me the ten rows today? That would help a lot." },
  { say: "“Translate to Spanish”", was: "See you on Thursday at eleven.", now: "Nos vemos el jueves a las once." },
];
/** How loud somebody is who says a few words. */
const says = (t: number) => (t > 0.2 && t < 1.65 ? 0.35 + 0.6 * Math.abs(Math.sin(t * 7.3) * Math.sin(t * 3.1 + 1)) : 0);
type Step = "marks" | "hears" | "works" | "done";
/** A text is selected, something is said, and the text is another one. */
function Shows() {
  const [turn, setTurn] = useState(0);
  const [step, setStep] = useState<Step>("marks");
  const at = useRef(0);
  useEffect(() => {
    at.current = performance.now();
    if (calm()) return;
    const t = window.setTimeout(
      () => {
        if (step === "marks") setStep("hears");
        else if (step === "hears") setStep("works");
        else if (step === "works") setStep("done");
        else {
          setTurn((n) => n + 1);
          setStep("marks");
        }
      },
      { marks: 1300, hears: 1900, works: 800, done: 3400 }[step],
    );
    return () => window.clearTimeout(t);
  }, [step]);
  const a = ASKS[turn % ASKS.length];
  const goal = step === "hears" ? shines(() => says((performance.now() - at.current) / 1000), blue()) : step === "works" ? full(blue()) : none;
  return (
    <div className="turned" role="img" aria-label="A selected text is changed by saying what should happen to it">
      <span className="label">Your text</span>
      <p className="as-typed">
        <AnimatePresence mode="wait" initial={false}>
          <motion.span key={`${turn}${step === "done"}`} initial={{ opacity: 0, ...hazy(6) }} animate={{ opacity: 1, ...hazy(0) }} exit={{ opacity: 0, ...hazy(6), transition: { duration: 0.14 } }} transition={{ duration: 0.3 }}>
            <span className={`marked${step === "done" ? "" : " on"}`}>{step === "done" ? a.now : a.was}</span>
          </motion.span>
        </AnimatePresence>
      </p>
      <span className="label">You say</span>
      <div className="heard-as">
        <Moon tile size={30} rows={7} star turns={step === "works"} stiff={step === "hears" ? 420 : 170} step={0.012} dark={0.24} goal={goal} of={step} live={step === "hears" || step === "works"} />
        <AnimatePresence mode="popLayout" initial={false}>
          <motion.span key={step === "marks" && !calm() ? "none" : `${turn}`} initial={{ opacity: 0, x: -6 }} animate={{ opacity: step === "marks" && !calm() ? 0 : step === "done" ? 0.55 : 1, x: 0 }} exit={{ opacity: 0, transition: { duration: 0.12 } }} transition={quick}>
            {step === "marks" && !calm() ? "" : a.say}
          </motion.span>
        </AnimatePresence>
      </div>
    </div>
  );
}

/** Without a model there is nobody who could follow a command. */
function Needs() {
  const { go } = useNav();
  return (
    <button type="button" className="where" onClick={() => go({ page: "settings", tab: "models", find: "services" })}>
      Connect ChatGPT or another service to use this <span>Choose</span>
    </button>
  );
}

function Whose() {
  const { settings: s, update } = useWorld();
  return (
    <Segments
      label="The key for commands"
      value={shares(s) ? "same" : "own"}
      set={(v) =>
        update((s) => {
          if (v === "own") return ownKeys(s);
          // Held, it gives commands. Tapped, it dictates.
          s.hotkeys.command = s.hotkeys.dictate;
          if (s.hotkeys.dictate_mode === "hold") s.hotkeys.dictate_mode = "hybrid";
        })
      }
      options={[
        { value: "same", name: "Same key" },
        { value: "own", name: "Its own" },
      ]}
    />
  );
}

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

const READING: { value: SelectionMethod; name: string; note: string }[] = [
  { value: "copy", name: "Copy it for a moment", note: "Reliable. What you had copied is put back." },
  ...(isLinux ? [{ value: "primary" as const, name: "Read the primary selection", note: "Without pressing keys, but it may be an old one." }] : []),
  { value: "none", name: "Leave it alone", note: "Commands always write something new then." },
];

export const Commands: PageOf = {
  tab: "commands",
  intro: "Select text in any app and say what to do with it. With nothing selected, it writes something new.",
  cards: [
    {
      rows: {
        commands: {
          name: "Commands",
          on: ({ settings: s }) => s.command.enabled,
          turn: ({ update }, v) => update((s) => void (s.command.enabled = v)),
          below: ({ settings: s, usable }) => s.command.enabled && (usable(s.command.llm) ? <Shows /> : <Needs />),
          words: "voice command off on",
        },
        command: {
          name: "Command key",
          when: ({ settings: s }) => s.command.enabled,
          hint: ({ settings: s, os }) =>
            shares(s) ? (
              <>
                {isCopilotKey(s.hotkeys.dictate) ? "Double-tap" : "Hold"} <Keys accel={s.hotkeys.dictate} os={os} /> and say what you want. A tap dictates.
              </>
            ) : (
              { hold: "Hold it while you say the command.", toggle: "Tap it, say the command, and tap it again.", hybrid: "Tap it and speak, or hold it while you speak." }[s.hotkeys.command_mode]
            ),
          control: () => <Whose />,
          words: "hotkey shortcut key keyboard",
        },
        commandKey: {
          name: "Its key",
          title: "Key for commands",
          when: ({ settings: s }) => s.command.enabled && !shares(s),
          control: ({ settings: s, update, os }) => (
            <>
              <Segments<HotkeyMode>
                label="Tap or hold"
                value={s.hotkeys.command_mode}
                set={(v) => update((s) => void (s.hotkeys.command_mode = v))}
                options={[
                  { value: "toggle", name: "Tap" },
                  { value: "hold", name: "Hold" },
                  { value: "hybrid", name: "Either" },
                ]}
              />
              <HotkeyRecorder name="command" label="The key for commands" value={s.hotkeys.command} os={os} onChange={(v) => update((s) => void (s.hotkeys.command = v))} />
            </>
          ),
          words: "hotkey shortcut key keyboard tap hold",
        },
      },
    },
    {
      title: "Quick actions",
      note: ({ settings: s }) => (s.general.show_tray_icon ? `For what you ask often. Select text and pick one in the ${trayName}, under “Apply to Selection”.` : "For what you ask often. Other apps and scripts can start them."),
      rows: {
        actions: {
          title: "Quick actions",
          below: ({ settings: s, update }) => (
            <Pairs
              list={s.command.quick_actions}
              get={(a) => [a.name, a.prompt]}
              put={(i, which, v) => update((s) => void (s.command.quick_actions[i][which ? "prompt" : "name"] = v))}
              names={["Name", "What to do with your text"]}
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
          hint: ({ settings: s }) => (s.command.trigger_word.trim() ? `Start with it to give a command: “${s.command.trigger_word.trim()}, make this formal.”` : "Without one, only the key starts a command."),
          control: ({ settings: s, update }) => <Text value={s.command.trigger_word} placeholder="None" aria-label="Command word" onChange={(e) => update((s) => void (s.command.trigger_word = e.target.value))} />,
          words: "trigger wake jarvis",
        },
      },
    },
  ],
  rare: [
    {
      rows: {
        selected: {
          name: "Reading the selected text",
          hint: ({ settings: s }) => READING.find((r) => r.value === s.command.selection_method)?.note,
          control: ({ settings: s, update }) => <Pick label="Reading the selected text" value={s.command.selection_method} set={(v) => update((s) => void (s.command.selection_method = v))} options={READING.map(({ value, name }) => ({ value, name }))} />,
          words: "selection copy clipboard primary",
          options: READING.map((r) => r.name),
        },
        creativity: {
          name: "Creativity",
          hint: "How freely commands are written.",
          // The others do not let anybody choose it.
          when: ({ settings: s }) => !["chatgpt", "anthropic"].includes(s.command.llm.provider),
          control: ({ settings: s, update }) => <Slide label="Creativity" value={s.command.temperature} min={0} max={1.2} step={0.1} shown={s.command.temperature.toFixed(1)} set={(v) => update((s) => void (s.command.temperature = v))} />,
          words: "temperature",
        },
        askText: { name: "Instructions for the model", fold: true, below: () => <Texts />, words: "prompt" },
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
    },
  ],
};

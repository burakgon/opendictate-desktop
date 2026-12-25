import { useRef } from "react";
import { Button, Pick, Seg, Slide, Toggle } from "../../components/ui";
import { api, useDefaultPrompts, type OutputMethod, type OverlayPosition, type PasteShortcut, type Replacement } from "../../lib/api";
import { useNav } from "../../lib/nav";
import { computer, isLinux, isMac } from "../../lib/platform";
import { cleansUp } from "../../lib/writers";
import { Instructions, Pairs, useWorld, type PageOf, type World } from "./parts";

/** One sentence, as it is heard and as it is typed with what is set on this page. */
function Sample() {
  const { settings } = useWorld();
  const { replacements, trailing_space } = settings.dictation;
  const polish = cleansUp(settings);
  const swap = (text: string) =>
    replacements.reduce((t, { from, to }) => (from.trim() && to.trim() ? t.replace(new RegExp(from.trim().replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "gi"), () => to.trim()) : t), text);
  const gone = (text: string) => (polish ? <s>{text}</s> : text);
  const typed = polish
    ? "Hi Ines, the import format is attached. You can book a call under my booking link on Friday."
    : "hi ines um the import format is attached you can book a call under my booking link on thursday no friday";
  const linked = replacements.some((r) => r.from.trim().toLowerCase() === "my booking link");
  return (
    <div className="sample">
      <p>
        hi ines {gone("um")} the import format is attached you can book a call under {linked ? <u>my booking link</u> : "my booking link"} on {gone("thursday no")} friday
      </p>
      <p>
        {swap(typed)}
        <i className={trailing_space ? "cursor after" : "cursor"} />
      </p>
    </div>
  );
}

function CleanUp() {
  const { settings, update } = useWorld();
  const defaults = useDefaultPrompts();
  return <Instructions label="Instructions for the clean-up" value={settings.dictation.polish_prompt} original={defaults?.polish ?? ""} onChange={(v) => update((s) => void (s.dictation.polish_prompt = v))} />;
}

/** Where to choose who cleans up. Whoever comes from here wants it. */
function ToModels() {
  const { update } = useWorld();
  const { go } = useNav();
  return (
    <Button
      onClick={() => {
        update((s) => void (s.dictation.polish = true));
        go({ page: "settings", tab: "models", find: "m_clean" });
      }}
    >
      Choose a model
    </Button>
  );
}

/** How loud the sounds are. All the way down there are none. */
function Sounds() {
  const { settings, update } = useWorld();
  const { sounds, sound_volume } = settings.audio;
  const value = sounds ? Math.round(sound_volume * 100) : 0;
  const wait = useRef<number | undefined>(undefined);
  const set = (v: number) => {
    update((s) => {
      s.audio.sounds = v > 0;
      if (v) s.audio.sound_volume = v / 100;
    });
    // To be heard once it is saved.
    window.clearTimeout(wait.current);
    if (v) wait.current = window.setTimeout(() => api.playSound("start"), 500);
  };
  return <Slide label="Volume" value={value} min={0} max={100} step={5} shown={value ? `${value} %` : "Off"} onChange={set} />;
}

const strip = (w: World): OverlayPosition | "no" => (w.settings.general.show_overlay && overlay(w) ? w.settings.general.overlay_position : "no");
const overlay = (w: World) => w.system?.environment.overlay_available ?? true;

const change = (i: number, which: 0 | 1, value: string) => (list: Replacement[]) => void (list[i][which ? "to" : "from"] = value);

export const Dictation: PageOf = {
  tab: "dictation",
  name: "Dictation",
  state: ({ settings: s }) => `${cleansUp(s) ? "Clean text" : "Word for word"}, ${{ paste: "pasted", type: "typed", clipboard: "copied" }[s.output.method]}`,
  picture: () => <Sample />,
  cards: [
    {
      title: "What is typed",
      rows: {
        clean: {
          name: "Turn what I say into clean text",
          hint: ({ settings: s }) =>
            `Punctuation, false starts and “um”s are taken care of, and what you say about the form is followed: “new paragraph”, “make that a list”, “scratch that”. ${s.dictation.polish_model.provider ? "If it fails, you get exactly what was heard." : "That takes a model, and none is chosen for it."}`,
          control: ({ settings: s, update }) => (s.dictation.polish_model.provider ? <Toggle label="Clean text" checked={s.dictation.polish} onChange={(v) => update((s) => void (s.dictation.polish = v))} /> : <ToModels />),
          words: "polish clean-up filler punctuation smart formatting",
        },
        replace: {
          name: "Replacements",
          hint: "For what you say often, and for words that keep being misheard.",
          below: ({ settings: s, update }) => (
            <Pairs
              list={s.dictation.replacements}
              get={(r) => [r.from, r.to]}
              set={(i, which, v) => update((s) => change(i, which, v)(s.dictation.replacements))}
              names={["When I say", "Type this"]}
              add="Add a replacement"
              onAdd={() => update((s) => void s.dictation.replacements.push({ from: "", to: "" }))}
              onRemove={(i) => update((s) => void s.dictation.replacements.splice(i, 1))}
            />
          ),
          words: "snippet text expansion substitute",
        },
        space: {
          name: "Add a space at the end",
          hint: "So that the next sentence can follow.",
          control: ({ settings: s, update }) => <Toggle label="Add a space at the end" checked={s.dictation.trailing_space} onChange={(v) => update((s) => void (s.dictation.trailing_space = v))} />,
          words: "trailing",
        },
      },
    },
    {
      title: "How it gets there",
      rows: {
        insert: {
          name: "Insert it by",
          hint: ({ settings: s }) =>
            ({
              paste: "Quick, and works in every language.",
              type: isLinux ? "Key by key. On Linux, what can’t be typed is pasted." : "Key by key. Leaves the clipboard alone, but is slower for long texts.",
              clipboard: "You paste it yourself.",
            })[s.output.method],
          control: ({ settings: s, update }) => (
            <Seg<OutputMethod>
              label="Insert it by"
              value={s.output.method}
              onChange={(v) => update((s) => void (s.output.method = v))}
              options={[
                { value: "paste", label: "Pasting" },
                { value: "type", label: "Typing" },
                { value: "clipboard", label: "Only copying" },
              ]}
            />
          ),
          words: "paste type clipboard output",
        },
        back: {
          name: "Put back what was on the clipboard",
          when: ({ settings: s }) => s.output.method !== "clipboard",
          control: ({ settings: s, update }) => <Toggle label="Put back the clipboard" checked={s.output.restore_clipboard} onChange={(v) => update((s) => void (s.output.restore_clipboard = v))} />,
          words: "restore",
        },
      },
    },
    {
      title: "While you speak",
      rows: {
        strip: {
          name: "Show that OpenDictate is listening",
          hint: (w) =>
            overlay(w)
              ? undefined
              : `Your desktop can’t keep a small window above the others without taking the keyboard away from them. There are sounds${w.settings.general.show_tray_icon ? ", and the icon in the system tray" : ""}.`,
          control: (w) => (
            <Pick
              label="Where"
              disabled={!overlay(w)}
              value={strip(w)}
              onChange={(v) =>
                w.update((s) => {
                  s.general.show_overlay = v !== "no";
                  if (v !== "no") s.general.overlay_position = v;
                })
              }
              options={[
                { value: "bottom", label: "At the bottom of the screen" },
                { value: "top", label: "At the top of the screen" },
                { value: "no", label: "Not at all" },
              ]}
            />
          ),
          words: "overlay strip position window",
        },
        sounds: { name: "Sounds", hint: "When recording starts and stops.", control: () => <Sounds />, words: "volume beep quiet mute" },
        pause: {
          name: "Pause music and videos",
          when: () => isLinux,
          control: ({ settings: s, update }) => <Toggle label="Pause music and videos" checked={s.audio.pause_media} onChange={(v) => update((s) => void (s.audio.pause_media = v))} />,
          words: "media player mpris",
        },
      },
    },
    {
      title: "Afterwards",
      rows: {
        history: {
          name: "Keep a list of what I dictate",
          hint: `On this ${computer} only.`,
          control: ({ settings: s, update }) => <Toggle label="Keep a list" checked={s.general.history_enabled} onChange={(v) => update((s) => void (s.general.history_enabled = v))} />,
          words: "history privacy log",
        },
      },
    },
  ],
  rare: {
    cleanText: { name: "Instructions for the clean-up", fold: true, below: () => <CleanUp />, words: "prompt" },
    pasteWith: {
      name: "Paste with",
      when: ({ settings: s }) => s.output.method === "paste",
      control: ({ settings: s, update }) => (
        <Pick<PasteShortcut>
          label="Paste with"
          value={isMac && s.output.paste_shortcut !== "ctrl_shift_v" ? "auto" : s.output.paste_shortcut}
          onChange={(v) => update((s) => void (s.output.paste_shortcut = v))}
          options={
            isMac
              ? [
                  { value: "auto", label: "⌘V" },
                  { value: "ctrl_shift_v", label: "⇧⌘V", note: "Without formatting" },
                ]
              : [
                  { value: "auto", label: "Whatever the app expects" },
                  { value: "ctrl_v", label: "Ctrl+V" },
                  { value: "ctrl_shift_v", label: "Ctrl+Shift+V", note: "For terminals" },
                  { value: "shift_insert", label: "Shift+Insert" },
                ]
          }
        />
      ),
      words: "ctrl v terminal shortcut",
    },
    longest: {
      name: "Stop by itself after",
      control: ({ settings: s, update }) => (
        <Pick
          label="Longest recording"
          value={String(s.audio.max_seconds)}
          onChange={(v) => update((s) => void (s.audio.max_seconds = Number(v)))}
          options={[60, 180, 300, 600, 1200].map((n) => ({ value: String(n), label: n === 60 ? "1 minute" : `${n / 60} minutes` }))}
        />
      ),
      words: "limit maximum length",
    },
    trim: {
      name: "Leave out the silence before and after",
      control: ({ settings: s, update }) => <Toggle label="Leave out silence" checked={s.audio.trim_silence} onChange={(v) => update((s) => void (s.audio.trim_silence = v))} />,
      words: "trim",
    },
  },
};

import { useEffect, useState } from "react";
import { Issues } from "../components/Issues";
import { SearchField, Sheet } from "../components/Sheet";
import { Entry, Keys, Link, cx, useSay } from "../components/ui";
import { api, useEvent, type HistoryEntry, type Stats } from "../lib/api";
import { count, day, length, shortModel, time } from "../lib/format";
import { isCopilotKey, sameAccelerator } from "../lib/keys";
import { useNav } from "../lib/nav";
import { useStore } from "../lib/store";

const KINDS = { dictation: "Dictated", command: "Command", action: "Quick action" };

/** How to dictate, with the keys the user has chosen. */
export function HowTo() {
  const { settings, system } = useStore();
  const os = system?.environment.os;
  const h = settings.hotkeys;
  const commands = settings.command.enabled;
  const shared = commands && sameAccelerator(h.dictate, h.command);
  const dictate = shared ? "Tap" : h.dictate_mode === "hold" ? "Hold" : "Press";
  return (
    <p className="leading-[26px]">
      {dictate} <Keys accel={h.dictate} os={os} /> and speak: what you say is typed where your cursor is.
      {commands &&
        (shared ? (
          <> {isCopilotKey(h.command) ? "Double-tap" : "Hold"} it to say what should happen to the text you have selected.</>
        ) : (
          <>
            {" "}
            With <Keys accel={h.command} os={os} /> you say what should happen to the text you have selected.
          </>
        ))}
    </p>
  );
}

function Row({ entry: e, first, onDelete }: { entry: HistoryEntry; first: boolean; onDelete: () => void }) {
  const [open, setOpen] = useState(false);
  const say = useSay();
  const said = e.transcript.trim() !== e.text.trim();
  return (
    <Entry who={first && day(e.ts)} when={time(e.ts)} className={cx("group [&>.aside]:pt-2", first && "mt-3 first:mt-0")}>
      <div className="relative -mx-3 rounded-md px-3 py-2 hover:bg-well">
        <div className={cx("selectable whitespace-pre-wrap", !open && "line-clamp-4")} onClick={() => !window.getSelection()?.toString() && setOpen(!open)}>
          {e.text}
        </div>
        {open && (
          <dl className="selectable mt-2 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-small">
            {said && (
              <>
                <dt className="text-ink-2">{e.kind === "dictation" ? "Heard" : "Asked for"}</dt>
                <dd className="whitespace-pre-wrap">{e.transcript}</dd>
              </>
            )}
            {e.selection && (
              <>
                <dt className="text-ink-2">Selected</dt>
                <dd className="line-clamp-6 whitespace-pre-wrap">{e.selection}</dd>
              </>
            )}
            <dt className="text-ink-2">{KINDS[e.kind]}</dt>
            <dd className="text-ink-2">
              {[e.app && `in ${e.app}`, `${length(e.audio_secs)} of speech`, `ready after ${(e.latency_ms / 1000).toFixed(1)} s`, [e.stt_model, e.llm_model].filter(Boolean).map((m) => shortModel(m!)).join(" and ")]
                .filter(Boolean)
                .join(", ")}
            </dd>
          </dl>
        )}
        <div
          className={cx(
            "flex gap-4",
            // Over the end of the text, so that nothing moves while the mouse passes by.
            open ? "mt-1" : "pointer-events-none absolute right-0 top-0 rounded-md bg-well px-3 py-2 opacity-0 group-focus-within:pointer-events-auto group-focus-within:opacity-100 group-hover:pointer-events-auto group-hover:opacity-100",
          )}
        >
          <Link onClick={() => api.copy(e.text).then(() => say("Copied"))}>Copy</Link>
          <Link onClick={() => setOpen(!open)}>{open ? "Less" : "More"}</Link>
          <Link onClick={onDelete}>Delete</Link>
        </div>
      </div>
    </Entry>
  );
}

export function Dictations() {
  const { settings } = useStore();
  const { go } = useNav();
  const say = useSay();
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [stats, setStats] = useState<Stats | null>(null);
  const [query, setQuery] = useState("");
  const load = () => {
    api.history().then(setEntries);
    api.stats().then(setStats);
  };
  useEffect(load, []);
  useEvent("od://history", load);
  if (!entries) return <Sheet>{null}</Sheet>;

  const words = query.trim().toLowerCase();
  const shown = words ? entries.filter((e) => `${e.text}\n${e.transcript}`.toLowerCase().includes(words)) : entries;
  // Typing takes about 40 words a minute.
  const saved = stats ? (stats.words / 40) * 60 - stats.audio_secs : 0;

  return (
    <Sheet name="dictations">
      <Issues page="dictations" />
      <Entry className="mb-5">
        <HowTo />
        {stats && stats.words > 0 && (
          <p className="mt-1 text-ink-2">
            {count(stats.words, "word")} so far{saved > 600 && `, about ${length(saved)} faster than typing them`}. <Link onClick={() => go({ page: "settings", tab: "dictation" })}>Settings</Link>
          </p>
        )}
      </Entry>
      {entries.length > 0 && (
        <Entry className="mb-3">
          <SearchField value={query} onChange={setQuery} placeholder="Search in what you dictated" />
        </Entry>
      )}
      {shown.map((e, i) => (
        <Row
          key={e.id}
          entry={e}
          first={i === 0 || day(shown[i - 1].ts) !== day(e.ts)}
          onDelete={() => {
            setEntries(entries.filter((x) => x.id !== e.id));
            api.deleteHistory(e.id);
          }}
        />
      ))}
      <Entry className="mt-4">
        {entries.length === 0 ? (
          <p className="text-ink-2">{settings.general.history_enabled ? "What you dictate is listed here, on this computer only." : "What you dictate isn’t kept. You can change that in the settings."}</p>
        ) : shown.length === 0 ? (
          <p className="text-ink-2">Nothing was found for “{query.trim()}”.</p>
        ) : (
          !words && (
            <Link
              className="text-small"
              onClick={async () => {
                if (!(await api.confirm("Delete all dictations?", "The list is emptied. Meetings stay.", "Delete All"))) return;
                await api.clearHistory();
                load();
                say("Deleted");
              }}
            >
              Delete all
            </Link>
          )
        )}
      </Entry>
    </Sheet>
  );
}

// What the page of a meeting has both while it is being recorded and afterwards.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Editable, useSay } from "../../components/ui";
import { errorText, meetings, type Meeting } from "../../lib/api";
import { useLeaving } from "../../lib/leaving";

export type Change = (f: (m: Meeting) => Meeting) => void;

/** What a meeting is called that has no title. */
export function fallback(m: Meeting): string {
  return { computer: "Call", room: "Meeting in the room", file: "Recording" }[m.kind];
}

export function Title({ meeting, change, live }: { meeting: Meeting; change: Change; live?: boolean }) {
  const say = useSay();
  return (
    <h1>
      <Editable
        value={meeting.title}
        label="Title"
        hint={live ? "What is this meeting about?" : fallback(meeting)}
        onChange={(title) => {
          change((m) => ({ ...m, title }));
          meetings.rename(meeting.id, title).catch((e) => say(errorText(e), true));
        }}
      />
    </h1>
  );
}

/** What the user writes down. Saved shortly after the last key. */
export function Notes({ meeting, change, live }: { meeting: Meeting; change: Change; live?: boolean }) {
  const say = useSay();
  const [text, setText] = useState(meeting.notes);
  const field = useRef<HTMLTextAreaElement>(null);
  const timer = useRef<number | undefined>(undefined);
  const latest = useRef(meeting.notes);
  const save = () => {
    window.clearTimeout(timer.current);
    if (timer.current === undefined) return;
    timer.current = undefined;
    const notes = latest.current;
    change((m) => ({ ...m, notes }));
    return meetings.notes(meeting.id, notes).catch((e) => say(errorText(e), true));
  };
  const leave = useRef(save);
  leave.current = save;
  useEffect(() => () => void leave.current(), []);
  useLeaving(save);
  // It grows with what is in it: the page scrolls, not the field.
  useLayoutEffect(() => {
    const el = field.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${el.scrollHeight}px`;
  }, [text]);
  return (
    <textarea
      ref={field}
      className="notes"
      autoFocus={live}
      aria-label="Notes"
      spellCheck={false}
      value={text}
      placeholder={live ? "Your notes. What you write here is given more weight in the summary." : "No notes. What you add here is used when the summary is written again."}
      onChange={(e) => {
        setText(e.target.value);
        latest.current = e.target.value;
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(save, 600);
      }}
      onBlur={save}
    />
  );
}

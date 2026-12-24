import { useEffect, useState } from "react";
import { Play } from "../../components/icons";
import { Button, Link, MenuItem, MenuLine, Popover, Text, cx, useSay } from "../../components/ui";
import { errorText, meetings, type Line, type Meeting, type Person } from "../../lib/api";
import { length } from "../../lib/format";
import { useStore } from "../../lib/store";
import { usePlayer } from "./player";

/** A passage that shows a voice well: long enough, and nobody else in it. */
function sample(lines: Line[], who: number): Line | undefined {
  const own = lines.filter((l) => l.speaker === who);
  return own.find((l) => l.end - l.start >= 4) ?? [...own].sort((a, b) => b.end - b.start - (a.end - a.start))[0];
}

/** Who somebody is. `turn`: only this part of the transcript may be someone else's. */
export function PersonMenu({ meeting, person, turn, close }: { meeting: Meeting; person: Person | null; turn?: [number, number]; close: () => void }) {
  const { settings } = useStore();
  const player = usePlayer();
  const say = useSay();
  const [name, setName] = useState(person?.known ? person.label : "");
  const [known, setKnown] = useState<string[]>([]);
  useEffect(() => void meetings.names().then(setKnown, console.error), []);

  const id = meeting.id;
  const act = (what: Promise<unknown>) => {
    close();
    what.catch((e) => say(errorText(e), true));
  };
  const others = meeting.speakers.filter((s) => s.id !== person?.id);
  const typed = name.trim().toLowerCase();
  const here = others.filter((o) => o.known).map((o) => o.label);
  const offers = typed && person?.label.toLowerCase() !== typed ? known.filter((n) => n.toLowerCase().includes(typed) && n.toLowerCase() !== typed).slice(0, 4) : [];
  const same = here.find((h) => h.toLowerCase() === typed);
  const voice = person && sample(meeting.lines, person.id);

  return (
    <div className="p-1">
      {person && (
        <div className="px-2.5 pb-1.5 pt-2">
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              if (name.trim() !== person.label) act(meetings.nameSpeaker(id, person.id, name));
              else close();
            }}
          >
            <Text autoFocus value={name} placeholder={person.known ? "Name" : `Who is ${person.label}?`} aria-label="Name" onChange={(e) => setName(e.target.value)} />
            <Button type="submit" primary disabled={!name.trim()}>
              {same ? "Merge" : "Save"}
            </Button>
          </form>
          {same && <p className="mt-1.5 text-small text-ink-2">{same} is in this meeting already. The two become one person.</p>}
          {offers.length > 0 && (
            <div className="mt-1.5 flex flex-wrap gap-x-3">
              {offers.map((n) => (
                <Link key={n} onClick={() => act(meetings.nameSpeaker(id, person.id, n))}>
                  {n}
                </Link>
              ))}
            </div>
          )}
          <div className="mt-2 flex items-center gap-3 text-small text-ink-2">
            {voice && player.ready && (
              <button type="button" className="inline-flex items-center gap-1 hover:text-ink" onClick={() => player.play(voice.start, Math.min(voice.end, voice.start + 8))}>
                <Play size={12} /> Listen
              </button>
            )}
            <span>Spoke for {length(person.secs)}</span>
          </div>
          {voice && !person.known && <p className="mt-1.5 line-clamp-3 text-small text-ink-2">“{voice.text}”</p>}
        </div>
      )}
      {person && !person.me && (meeting.kind !== "computer" || meeting.company) && (
        <MenuItem onClick={() => act(meetings.me(id, person.id))}>This is me{settings.meetings.my_name ? ` (${settings.meetings.my_name})` : ""}</MenuItem>
      )}
      {turn && (
        <>
          <MenuLine />
          <div className="px-2.5 pb-0.5 pt-1 text-small text-ink-2">Only this passage was said by</div>
          {others.map((o) => (
            <MenuItem key={o.id} onClick={() => act(meetings.reassign(id, turn[0], turn[1], o.id))}>
              {o.me ? "You" : o.label}
            </MenuItem>
          ))}
          <MenuItem onClick={() => act(meetings.reassign(id, turn[0], turn[1], null))}>Someone else</MenuItem>
        </>
      )}
    </div>
  );
}

/** Everyone who spoke. Voices without a name ask for one. */
export function People({ meeting, onPoint }: { meeting: Meeting; onPoint: (who: number | null) => void }) {
  const people = [...meeting.speakers].sort((a, b) => Number(a.me) - Number(b.me));
  if (!people.length) return null;
  return (
    <span className="text-ink-2">
      {people.map((p, i) => (
        <span key={p.id}>
          {i > 0 && (i === people.length - 1 ? " and " : ", ")}
          <Popover
            className="w-[290px]"
            button={(props) => (
              <button
                {...props}
                type="button"
                className={cx("rounded-sm", p.known || p.me ? "hover:text-ink" : "link")}
                onMouseEnter={() => onPoint(p.id)}
                onMouseLeave={() => onPoint(null)}
              >
                {p.me ? "you" : p.label}
              </button>
            )}
          >
            {(close) => <PersonMenu meeting={meeting} person={p} close={close} />}
          </Popover>
        </span>
      ))}
    </span>
  );
}

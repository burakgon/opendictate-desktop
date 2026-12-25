import { useEffect, useState } from "react";
import { Play } from "../../components/icons";
import { Button, cx, Mark, MenuItem, Popover, Text, useSay } from "../../components/ui";
import { errorText, meetings, type Line, type Meeting, type Person } from "../../lib/api";
import { length } from "../../lib/format";
import { useStore } from "../../lib/store";
import { coloursOf } from "../../lib/voices";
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
  const colours = coloursOf(meeting.speakers);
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
    <>
      {person && (
        <div className="about">
          <form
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
          {same && <p>{same} is in this meeting already. The two become one person.</p>}
          {offers.length > 0 && (
            <div className="offers">
              {offers.map((n) => (
                <Button key={n} onClick={() => act(meetings.nameSpeaker(id, person.id, n))}>
                  {n}
                </Button>
              ))}
            </div>
          )}
          {voice && !person.known && <p>“{voice.text}”</p>}
          <p className="spoke">
            Spoke for {length(person.secs)}
            {voice && player.ready && (
              <Button onClick={() => player.play(voice.start, Math.min(voice.end, voice.start + 8))}>
                <Play />
                Listen
              </Button>
            )}
          </p>
        </div>
      )}
      {person && !person.me && (meeting.kind !== "computer" || meeting.company) && (
        <MenuItem onClick={() => act(meetings.me(id, person.id))}>This is me{settings.meetings.my_name ? ` (${settings.meetings.my_name})` : ""}</MenuItem>
      )}
      {turn && (
        <>
          <h4>Only this passage was said by</h4>
          {others.map((o) => (
            <button key={o.id} type="button" role="menuitem" onClick={() => act(meetings.reassign(id, turn[0], turn[1], o.id))}>
              <Mark who={colours.get(o.id)} />
              <span>{o.me ? "You" : o.label}</span>
            </button>
          ))}
          <MenuItem onClick={() => act(meetings.reassign(id, turn[0], turn[1], null))}>Someone else</MenuItem>
        </>
      )}
    </>
  );
}

/** Everyone who spoke. Whoever is pointed at stands out in the print; voices without a name ask for one. */
export function People({ meeting }: { meeting: Meeting }) {
  const { point } = usePlayer();
  const colours = coloursOf(meeting.speakers);
  const people = [...meeting.speakers].sort((a, b) => Number(b.me) - Number(a.me));
  if (!people.length) return null;
  return (
    <div className="people">
      {people.map((p) => (
        <Popover
          key={p.id}
          className="person"
          most={640}
          button={(props) => (
            <button
              {...props}
              type="button"
              className={cx("who", !p.known && !p.me && "asks")}
              title={p.known || p.me ? undefined : "Who is this?"}
              onMouseEnter={() => point({ person: colours.get(p.id) })}
              onMouseLeave={() => point({})}
            >
              <Mark who={colours.get(p.id)} />
              {p.me ? "You" : p.label}
            </button>
          )}
        >
          {(close) => <PersonMenu meeting={meeting} person={p} close={close} />}
        </Popover>
      ))}
    </div>
  );
}

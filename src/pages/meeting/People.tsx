// Who somebody is. A voice without a name asks for one, and a name can be changed at any time.

import { useEffect, useState, type ReactNode } from "react";
import { Avatar } from "../../components/Avatar";
import { Down, People, Plus } from "../../components/icons";
import { Fits } from "../../components/parts";
import { PlayIcon } from "../../components/PlayIcon";
import { cx, MenuItem, MenuLine, Popover, Text } from "../../components/ui";
import { api, meetings, type Line, type Meeting } from "../../lib/api";
import { castOf, YOU } from "../../lib/people";
import { pause, player, seek } from "../../lib/player";
import { castIn } from "../../lib/sound";
import { failed } from "../../lib/say";

/** Writes a meeting down again. `apart`: not only the user was at the microphone. */
export async function listenAgain(m: Meeting, apart = false) {
  const about = `The transcript${m.summary ? " and the summary are" : " is"} written again from the recording. What you have changed in ${m.summary ? "them" : "it"} is lost, except for corrected words.`;
  if (await api.confirm(apart ? "Tell the voices apart?" : "Transcribe it again?", about, "Transcribe Again")) (apart ? meetings.tellApart : meetings.listenAgain)(m.id).catch(failed);
}

/** Something they said, long enough to know the voice, and nobody else in it. */
function sample(lines: Line[], who: number): number {
  const own = lines.map((l, i) => ({ l, i })).filter((x) => x.l.speaker === who);
  const long = own.find((x) => x.l.end - x.l.start >= 4) ?? [...own].sort((a, b) => b.l.end - b.l.start - (a.l.end - a.l.start))[0];
  return long?.i ?? -1;
}

/** The colour a name would get here. */
const asNamed = (label: string) => castOf([{ label, known: true, me: false }])[0];

/** `who` is a place in `speakers`, or -1. `part`: only these lines may be somebody else's. */
function Names({ m, who, part, close }: { m: Meeting; who: number; part?: [number, number]; close: () => void }) {
  const p = player.use();
  const cast = castIn(m);
  const person = m.speakers[who];
  const own = person?.known && !person.me ? person.label : "";
  const [text, setText] = useState(own);
  const [known, setKnown] = useState<string[]>([]);
  const [splits, setSplits] = useState(!person);
  useEffect(() => void meetings.names().then(setKnown, console.error), []);

  const act = (what: Promise<unknown>) => {
    close();
    what.catch(failed);
  };
  const name = (n: string) => {
    if (!n.trim() || n.trim() === person.label) return close();
    act(meetings.nameSpeaker(m.id, person.id, n.trim()));
  };
  const typed = text.trim().toLowerCase();
  const changed = !!typed && typed !== own.toLowerCase();
  const here = m.speakers.filter((s) => s !== person && s.known).map((s) => s.label);
  const offers = person && (changed || !own) ? [...new Set([...here, ...known])].filter((n) => n.toLowerCase().startsWith(typed) && n !== person.label).slice(0, 4) : [];
  const same = here.find((n) => n.toLowerCase() === typed);
  const at = person ? sample(m.lines, person.id) : -1;
  const said = m.lines[at];
  const plays = p.playing && p.from === said?.start;
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        // As it is written elsewhere, if it is known. Otherwise just as it was typed.
        if (person) name(offers.find((n) => n.toLowerCase() === typed) ?? text);
      }}
    >
      {person && !person.known && !person.me && said && (
        <button
          type="button"
          className="quote"
          disabled={!m.sound}
          aria-label={plays ? "Pause" : "Listen"}
          onClick={() => (plays ? pause() : seek(said.start, true, Math.min(said.end, said.start + 9)))}
        >
          {m.sound && <PlayIcon playing={plays} size={12} />}
          <span>“{said.text}”</span>
        </button>
      )}
      {person && <Text autoFocus value={text} placeholder={person.known ? "Name" : "Who is this?"} aria-label="Name" onFocus={(e) => e.target.select()} onChange={(e) => setText(e.target.value)} />}
      {offers.map((n) => (
        <button key={n} type="button" role="menuitem" onClick={() => name(n)}>
          <Avatar who={cast.find((c) => c.name === n) ?? asNamed(n)} size={20} />
          <span>{n}</span>
        </button>
      ))}
      {changed && !same && !offers.some((n) => n.toLowerCase() === typed) && (
        <button type="submit" role="menuitem">
          <span className="adds">
            <Plus size={14} />
          </span>
          <span>{person.known ? `Change to “${text.trim()}”` : `Add “${text.trim()}”`}</span>
        </button>
      )}
      {same && <p className="hint">{same} is here already. The two become one person.</p>}
      {/* In a call whoever is at the microphone is the user, unless others sit there, too. */}
      {person?.me && m.call && !m.company && m.sound && !m.work && (
        <MenuItem icon={<People />} note="Tells the voices at your microphone apart" onClick={() => (close(), listenAgain(m, true))}>
          Others were here with me…
        </MenuItem>
      )}
      {person && !person.me && (!m.call || m.company) && (
        <button type="button" role="menuitem" onClick={() => act(meetings.me(m.id, person.id))}>
          <Avatar who={YOU} size={20} />
          <span>This is me</span>
        </button>
      )}
      {part && (
        <>
          {person && <MenuLine />}
          {person && (
            <button type="button" role="menuitem" className="splits" aria-expanded={splits} onClick={() => setSplits(!splits)}>
              <span>Only this passage is someone else</span>
              <Down size={14} />
            </button>
          )}
          <Fits>
            {splits && (
              <>
                {!person && <p className="hint">Who said this?</p>}
                {m.speakers.map(
                  (s, i) =>
                    i !== who && (
                      <button key={s.id} type="button" role="menuitem" onClick={() => act(meetings.reassign(m.id, part[0], part[1], s.id))}>
                        <Avatar who={cast[i]} size={20} />
                        <span>{cast[i].name}</span>
                      </button>
                    ),
                )}
                <MenuItem icon={<span className="adds"><Plus size={14} /></span>} onClick={() => act(meetings.reassign(m.id, part[0], part[1], null))}>
                  A new voice
                </MenuItem>
              </>
            )}
          </Fits>
        </>
      )}
    </form>
  );
}

export function Who({ m, who, part, className, title, children }: { m: Meeting; who: number; part?: [number, number]; className?: string; title?: string; children: ReactNode }) {
  return (
    <Popover
      className="names-it"
      most={560}
      button={({ onClick, ...props }) => (
        <button type="button" className={cx(className, props["aria-expanded"] && "on")} aria-haspopup="dialog" title={title} onClick={onClick} {...props}>
          {children}
        </button>
      )}
    >
      {(close) => <Names m={m} who={who} part={part} close={close} />}
    </Popover>
  );
}

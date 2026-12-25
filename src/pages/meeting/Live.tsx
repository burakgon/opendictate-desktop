import { useEffect, useRef } from "react";
import { Fix } from "../../components/Fix";
import { Mic, MicOff, Pause, Play } from "../../components/icons";
import { Page } from "../../components/Page";
import { useRecording } from "../../components/Recorder";
import { Glass, IconButton, Notice } from "../../components/ui";
import { api, meetings, type Meeting } from "../../lib/api";
import { clock, time } from "../../lib/format";
import { onNow, sound, useNow } from "../../lib/live";
import { useNav } from "../../lib/nav";
import { onPaint } from "../../lib/theme";
import { drawBars, NOBODY, UNKNOWN } from "../../lib/voices";
import { Notes, Title, type Change } from "./parts";
import { Transcript } from "./Transcript";

/** A meeting while it is being recorded. */
export function Live({ meeting, change }: { meeting: Meeting; change: Change }) {
  const { go } = useNav();
  const muted = useNow((n) => !!n?.muted);
  const paused = useNow((n) => !!n?.paused);
  const problem = useNow((n) => n?.problem);
  const said = useRef<HTMLDivElement>(null);
  const low = useRef(true);
  const hitch = meeting.work?.hitch;
  const call = meeting.kind === "computer";
  const what = call ? `a call, ${muted ? "without your microphone" : `with your microphone${meeting.company ? " and those around you" : ""}`}` : "everyone around the microphone";

  // New lines push the old ones up, as long as the user is at the end.
  useEffect(() => {
    if (low.current) said.current?.scrollTo({ top: said.current.scrollHeight, behavior: "smooth" });
  }, [meeting.lines.length]);

  const discard = async () => {
    if (!(await api.confirm("Discard this recording?", "It is stopped, and nothing of it is kept.", "Discard"))) return;
    await meetings.discard();
    go({ page: "meetings" }, true);
  };

  return (
    <Page
      view="live"
      top={
        <>
          <span />
          <div className="group" data-tauri-drag-region="false">
            <Glass />
            <button type="button" className="word" onClick={discard}>
              Discard
            </button>
          </div>
        </>
      }
      shelf={<Shelf call={call} muted={muted} paused={paused} />}
    >
      <article className="doc live">
        <header>
          <p className="when">
            <span className="rec">{paused ? "Paused" : "Recording"}</span>
            {time(meeting.started)}, {what}
          </p>
          <Title meeting={meeting} change={change} live />
        </header>
        {problem && <Notice title={problem} />}
        {hitch && (
          <Notice title={hitch.text} action={<Fix trouble={hitch} />}>
            The recording goes on, and is written down as soon as that is possible.
          </Notice>
        )}
        <div className="cols">
          <Notes meeting={meeting} change={change} live />
          <aside className="now">
            <div
              ref={said}
              className="talk"
              onScroll={(e) => {
                const el = e.currentTarget;
                low.current = el.scrollHeight - el.scrollTop - el.clientHeight < 60;
              }}
            >
              {meeting.lines.length > 0 && <Transcript meeting={meeting} live />}
              {!paused && (
                <p className="speaking" aria-hidden="true">
                  <i />
                  <i />
                  <i />
                </p>
              )}
              {!meeting.lines.length && <p className="hint">What is said appears here, about a minute later.</p>}
            </div>
          </aside>
        </div>
      </article>
    </Page>
  );
}

function Shelf({ call, muted, paused }: { call: boolean; muted: boolean; paused: boolean }) {
  const { stop, busy } = useRecording();
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  return (
    <div className="shelf">
      <div className="player live">
        <Glass />
        <span className="time now rec">{clock(secs)}</span>
        <Heard paused={paused} />
        {call && (
          <IconButton className="play" label={muted ? "Turn the microphone on" : "Turn the microphone off"} onClick={() => meetings.mute(!muted)}>
            {muted ? <MicOff /> : <Mic />}
          </IconButton>
        )}
        <IconButton className="play" label={paused ? "Continue" : "Pause"} onClick={() => meetings.pause(!paused)}>
          {paused ? <Play /> : <Pause />}
        </IconButton>
      </div>
      <div className="stop">
        <Glass kind="tint" />
        <button type="button" disabled={busy} onClick={stop}>
          <i />
          Stop
        </button>
      </div>
    </div>
  );
}

/** The sound runs into the cursor: the user's own voice in ink, the others grey until they are told apart. */
function Heard({ paused }: { paused: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const beam = useRef<HTMLElement>(null);
  const still = useRef(paused);
  still.current = paused;
  useEffect(() => {
    const draw = () => {
      const w = box.current?.clientWidth;
      if (!w || !canvas.current) return;
      const n = Math.floor((w - 6) / 5);
      const bars = Array.from({ length: n }, (_, i) => {
        const b = sound[sound.length - n + i];
        const quiet = !b || b.v < 0.04;
        return { who: quiet ? NOBODY : b.mine ? 0 : UNKNOWN, v: quiet ? 0 : 0.12 + 0.88 * b.v, t: i, line: null };
      });
      drawBars(canvas.current, bars, { w, h: 36, pitch: 5, thick: 3, tone: (_, i) => (still.current ? 0.35 : Math.min(1, 0.12 + i / 14)) });
      Object.assign(canvas.current.style, { width: `${w}px`, height: "36px" });
      if (beam.current) beam.current.style.transform = `translateX(${w - 1}px)`;
    };
    const sized = new ResizeObserver(draw);
    if (box.current) sized.observe(box.current);
    const stops = [onNow(draw), onPaint(draw), () => sized.disconnect()];
    return () => stops.forEach((f) => f());
  }, []);
  return (
    <div ref={box} className="print">
      <canvas ref={canvas} className="all" aria-hidden="true" />
      <i ref={beam} className="beam" />
    </div>
  );
}

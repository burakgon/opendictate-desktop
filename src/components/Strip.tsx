import { useEffect, useRef } from "react";
import { useEvent, type Status } from "../lib/api";
import { clock } from "../lib/format";
import { usePaint } from "../lib/theme";
import { drawBars, NOBODY } from "../lib/voices";
import { cx, Mark } from "./ui";

/** What is being heard, running towards the cursor. */
function Heard({ on }: { on: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const levels = useRef<number[]>([]);
  const draw = () => {
    const c = canvas.current;
    if (!c?.clientWidth) return;
    const w = c.clientWidth;
    const n = Math.floor((w + 2) / 5);
    const bars = Array.from({ length: n }, (_, i) => {
      const v = levels.current[levels.current.length - n + i] ?? 0;
      return { who: v > 0.04 ? 0 : NOBODY, v, t: 0, line: null };
    });
    drawBars(c, bars, { w, h: 30, pitch: 5, thick: 3, tone: (_, i) => Math.min(1, 0.1 + i / 9) });
  };
  useEffect(() => {
    if (!on) levels.current = [];
    draw();
  }, [on]);
  usePaint(draw);
  useEvent<number>("od://level", (level) => {
    if (!on) return;
    levels.current = [...levels.current.slice(-120), Math.min(1, Math.sqrt(Math.max(0, level)) * 3.2)];
    draw();
  });
  return <canvas ref={canvas} aria-hidden="true" />;
}

/** What is shown at the edge of the screen while the user speaks. macOS draws the same natively
 *  (src-tauri/src/macos/overlay.rs). It can't be clicked: that would take the keyboard away from
 *  the app the words are for. */
export function Strip({ status: s, secs, trayIcon }: { status: Status; secs: number; trayIcon: boolean }) {
  const command = s.mode === "command" || s.mode === "action";
  // Text that has arrived needs no words. Text that is only on the clipboard does.
  const copied = s.phase === "done" && s.message !== "Inserted" && !!s.message;
  const state = s.phase === "recording" ? (command ? "command" : "listen") : s.phase === "processing" ? "think" : s.phase === "done" && !copied ? "done" : s.phase === "error" || s.phase === "notice" ? s.phase : "say";
  const recording = s.phase === "recording";
  const part = (name: string) => cx("in", name, state === name && "on");
  return (
    <div className="strip" data-state={state} data-short={state === "notice" && !s.detail ? "" : undefined} role="status">
      <div className={cx("in listen", recording && "on")}>
        {command ? <b>Command</b> : <span className="time">{clock(secs)}</span>}
        <Heard on={recording} />
      </div>
      <div className={part("think")}>
        <Mark who={0} />
      </div>
      <div className={part("done")}>
        <svg width="20" height="20" viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
          <path d="m4.4 9.6 3 3 6.2-7" />
        </svg>
      </div>
      <div className={part("say")}>
        <b>{copied ? (s.message === "Copied to clipboard" ? "Copied, ready to paste" : s.message) : (s.message ?? "Cancelled")}</b>
      </div>
      <div className={part("error")}>
        <span className="said-so">
          <b>{s.message ?? "That didn’t work."}</b>
          {s.retryable && <small>Your recording was kept. Try again from {trayIcon ? "the tray menu" : "the OpenDictate window"}.</small>}
        </span>
      </div>
      <div className={part("notice")}>
        {s.about === "recording" ? <i className="dot" /> : s.about === "done" && <Mark who={0} />}
        <span className="said-so">
          <b>{s.message}</b>
          {s.detail && <small>{s.detail}</small>}
        </span>
      </div>
      <i className="beam" />
    </div>
  );
}

import type { Status } from "../lib/api";
import { clock } from "../lib/format";
import { Wave } from "./Wave";
import { cx } from "./ui";

/** What is shown at the edge of the screen while the user speaks. macOS draws the same natively
 *  (src-tauri/src/macos/overlay.rs). */
export function Strip({ status: s, secs, trayIcon }: { status: Status; secs: number; trayIcon: boolean }) {
  const command = s.mode === "command" || s.mode === "action";
  const second = "text-small text-white-2";
  let body;
  switch (s.phase) {
    case "recording":
      body = (
        <>
          {command && <span className="text-white-2">Command</span>}
          <Wave event="od://level" bars={30} height={22} />
          <span className="min-w-[28px] text-right tabular-nums text-white-2">{clock(secs)}</span>
        </>
      );
      break;
    case "processing":
      body = (
        <span>
          {s.message ?? "Working"}
          <span className="caret" />
          {!!s.selection_chars && <span className="ml-3 text-white-2">{s.selection_chars.toLocaleString("en-US")} characters</span>}
        </span>
      );
      break;
    case "done":
      body = (
        <>
          <span className="truncate">{(s.preview || s.message || "").replace(/\n/g, " ")}</span>
          {s.preview && s.message === "Copied to clipboard" && <span className="shrink-0 text-white-2">Copied</span>}
        </>
      );
      break;
    case "error":
      body = (
        <div className="min-w-0">
          <div className="line-clamp-2 text-white-amber">{s.message ?? "That didn’t work."}</div>
          {s.retryable && <div className={second}>Your recording was kept. Try again from {trayIcon ? "the tray menu" : "the OpenDictate window"}.</div>}
        </div>
      );
      break;
    case "notice":
      body = (
        <>
          {s.about === "recording" && <span className="size-2 shrink-0 rounded-full bg-red" />}
          <div className="min-w-0">
            <div className={cx("truncate", s.about === "error" && "text-white-amber")}>{s.message}</div>
            {s.detail && <div className={cx("line-clamp-2", second)}>{s.detail}</div>}
          </div>
        </>
      );
      break;
    default:
      body = <span className="text-white-2">{s.message ?? "Cancelled"}</span>;
  }
  return <div className="strip">{body}</div>;
}

// All states of the strip at once: http://localhost:1420/overlay.html

import { emit } from "@tauri-apps/api/event";
import type { Root } from "react-dom/client";
import { Strip } from "../components/Strip";
import type { Status } from "../lib/api";
import { pretend } from "./mock";

const status = (s: Partial<Status>): Status => ({
  phase: "recording",
  mode: "dictate",
  message: null,
  preview: null,
  session: 1,
  selection_chars: null,
  step: null,
  retryable: false,
  detail: null,
  about: "",
  act: null,
  ...s,
});

const STATES: Status[] = [
  status({}),
  status({ mode: "command" }),
  status({ phase: "processing", message: "Writing it down" }),
  status({ phase: "processing", mode: "command", message: "Thinking", selection_chars: 1240 }),
  status({ phase: "done", preview: "Hi Ines, thanks for coming by on Friday. The format for the import is attached; a file from the old system would do.", message: "Inserted" }),
  status({ phase: "done", preview: "Running ten minutes late, please start without me.", message: "Copied to clipboard" }),
  status({ phase: "cancelled", message: "Cancelled" }),
  status({ phase: "error", message: "OpenRouter didn’t answer in time.", retryable: true }),
  status({ phase: "notice", message: "Recording the call", detail: "Tell the others that you are recording.", about: "recording" }),
  status({ phase: "notice", message: "The meeting is summed up", detail: "Outage, Pro price, support hire, Lisbon", about: "done" }),
];

export function show(root: Root) {
  pretend();
  let t = 0;
  window.setInterval(() => {
    t += 0.45;
    emit("od://level", Math.max(0, Math.sin(t * 0.31) * 0.05 + Math.sin(t * 1.7) * 0.02 + Math.random() * 0.03));
  }, 60);
  root.render(
    <div className="flex h-screen flex-col items-center justify-center gap-3" style={{ background: "#8d99a6" }}>
      {STATES.map((s, i) => (
        <Strip key={i} status={s} secs={7} trayIcon />
      ))}
    </div>,
  );
}

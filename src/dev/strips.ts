// What the strip does on Windows and Linux, one thing after another: http://localhost:1420/overlay.html
// `?take=typed` shows only that, `?take=typed&at=4.2` stops at that second, `?ground=250` is another screen behind it,
// `?cut` is Linux without a compositor.
// (On macOS: `OD_STRIPS=/some/folder cargo run`.)

import type { Status } from "../lib/api";
import { every } from "../lib/tick";
import { Strip } from "../strip/strip";
import type { Heard } from "../strip/voice";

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
  hint: null,
  words: [],
  ...s,
});
const words = (text: string) => text.split(" ").map((w) => ({ said: w, typed: w, tight: false }));
const RIGHT: Record<string, string> = { um: "", so: "", "let’s": "Let’s", thursday: "", no: "", wait: "", friday: "Friday", ten: "ten,", numbers: "numbers." };
const said = words("um so let’s meet on thursday no wait friday at ten and bring the numbers");
const typed = said.map((w) => ({ ...w, typed: RIGHT[w.said] ?? w.said }));
const step = (step: Status["step"], more: Partial<Status> = {}) => status({ phase: "processing", step, ...more });
const done = (message: string, more: Partial<Status> = {}) => status({ phase: "done", message, ...more });

const asked = words("make this shorter and a bit more friendly");
const asks = words("write a short thank you note to the whole support team for the long weekend and tell them that the customers have noticed it too");
const longer = words("so um i went through the numbers with kate this morning and the pro price is what people ask about most when they write to us we should answer that on the page itself and not in the help center where nobody looks and then i would like to try it for two weeks and see whether fewer people write");

/** What happens when, from when until when somebody speaks, and when it is over. */
const TAKES: Record<string, { tells: [number, Status][]; from?: number; talks?: number; ends: number }> = {
  typed: { tells: [[0, status({})], [4, step("transcribing")], [4.7, step("polishing", { words: said })], [6, step("inserting", { words: typed })], [6.02, done("Inserted")]], talks: 4, ends: 9 },
  quick: { tells: [[0, status({})], [2.5, step("transcribing")], [2.8, step("inserting", { words: words("See you on Friday.") })], [2.82, done("Inserted")]], talks: 2.5, ends: 6 },
  // A long text that is cleaned up: there is time to read it. And one that is typed as soon as it is written down.
  long: { tells: [[0, status({})], [4, step("transcribing")], [4.9, step("polishing", { words: longer })], [7.8, step("inserting", { words: longer.map((w) => ({ ...w, typed: RIGHT[w.said] ?? w.said })) })], [7.82, done("Inserted")]], talks: 4, ends: 10.5 },
  longest: { tells: [[0, status({})], [4, step("transcribing")], [4.9, step("polishing", { words: [...longer, ...longer, ...longer] })], [9.8, step("inserting", { words: [...longer, ...longer, ...longer] })], [9.82, done("Inserted")]], talks: 4, ends: 12.5 },
  "long-quick": { tells: [[0, status({})], [4, step("transcribing")], [4.9, step("inserting", { words: longer })], [4.92, done("Inserted")]], talks: 4, ends: 7.5 },
  // The key is held: it becomes a command after a moment. Then somebody speaks.
  command: {
    tells: [[0, status({ mode: "pending" })], [0.35, status({ mode: "command" })], [4.5, step("transcribing", { mode: "command" })], [5.1, step("thinking", { mode: "command", words: asked })], [5.4, step("thinking", { mode: "command", selection_chars: 214, words: asked })], [7.6, step("inserting", { mode: "command", words: asked })], [7.62, done("Inserted", { mode: "command" })]],
    from: 1.6,
    talks: 4.5,
    ends: 10,
  },
  // With a key of its own, and nothing is selected.
  writes: {
    tells: [[0, status({ mode: "command", hint: "Tap right Alt when you’re done" })], [6, step("transcribing", { mode: "command" })], [6.6, step("thinking", { mode: "command", selection_chars: 0, words: asks })], [8.6, step("inserting", { mode: "command", words: asks })], [8.62, done("Inserted", { mode: "command" })]],
    from: 1.2,
    talks: 3.4,
    ends: 11,
  },
  action: { tells: [[0, step("thinking", { mode: "action", selection_chars: 90, words: words("Fix grammar") })], [2, step("inserting", { mode: "action", words: words("Fix grammar") })], [2.02, done("Inserted", { mode: "action" })]], ends: 4.5 },
  bare: { tells: [[0, status({})], [2.5, step("transcribing")], [3.2, step("inserting")], [3.22, done("Inserted")]], talks: 2.5, ends: 6 },
  hint: { tells: [[0, status({ hint: "Tap right Ctrl when you’re done" })]], ends: 4 },
  copied: { tells: [[0, step("transcribing")], [0.5, step("inserting", { words: words("See you on Friday.") })], [0.52, done("Copied to clipboard")]], ends: 5 },
  cancelled: { tells: [[0, status({})], [1.6, status({ phase: "cancelled", message: "Cancelled" })]], talks: 1.6, ends: 3 },
  // What was said before that is still on its way.
  before: {
    tells: [[0, step("transcribing")], [0.6, status({ session: 2 })], [2, status({ phase: "cancelled", message: "Cancelled", session: 2 })], [3.2, step("transcribing")], [3.9, step("inserting", { words: typed })], [3.92, done("Inserted")]],
    talks: 2,
    ends: 7,
  },
  nothing: { tells: [[0, status({ phase: "cancelled", message: "No speech detected" })]], ends: 1.6 },
  error: { tells: [[0, status({ phase: "error", message: "OpenRouter didn’t answer in time.", retryable: true })]], ends: 4 },
  "long-error": { tells: [[0, status({ phase: "error", message: "The model “gpt-9” doesn’t exist, or your key may not use it. Choose another one in the settings, under Speech and AI, and then try again.", retryable: true })]], ends: 4 },
  recording: { tells: [[0, status({ phase: "notice", message: "Recording", detail: "Let everyone know.", about: "recording" })]], ends: 4 },
  ready: { tells: [[0, status({ phase: "notice", message: "The summary is ready", detail: "Outage, Pro price, support hire, Lisbon", about: "done" })]], ends: 4 },
  trouble: { tells: [[0, status({ phase: "notice", message: "The meeting needs you", detail: "The disk is full. Make some room, then open the meeting to go on.", about: "error" })]], ends: 4 },
};

/** Somebody who says a few words, and draws breath. */
function murmur(t: number): Heard {
  const word = Math.abs(Math.sin(t * 7.3) * Math.sin(t * 3.1 + 1)) ** 0.7;
  const silent = (t * 0.55) % 1 > 0.86;
  return { level: silent ? 0 : word * (0.725 + 0.275 * Math.sin(t * 0.9)), hiss: Math.sin(t * 4.1) > 0.82 ? 0.7 : 0.05 };
}

export function show(on: HTMLElement) {
  const query = new URLSearchParams(location.search);
  const ground = Number(query.get("ground") ?? 120);
  document.body.style.background = `rgb(${ground} ${ground} ${ground})`;
  Object.assign(on.style, { width: "616px", height: "168px", margin: "0 auto", position: "absolute", left: "calc(50% - 308px)", [query.has("top") ? "top" : "bottom"]: "0" });
  const strip = new Strip(on, query.has("top"));
  strip.day = ground > 128;
  if (query.has("plain")) strip.story.plain = true;
  if (query.has("cut")) {
    on.style.background = "#000";
    strip.cutOut(([x, y, w, h]) => (on.style.clipPath = `inset(${y}px ${616 - x - w}px ${168 - y - h}px ${x}px round ${Math.min(h / 2, 28)}px)`));
  }
  const names = query.has("take") ? [query.get("take")!] : Object.keys(TAKES);

  let t = 0;
  let turn = 0;
  let told = 0;
  const go = (dt: number) => {
    const take = TAKES[names[turn % names.length]];
    for (; told < take.tells.length && take.tells[told][0] <= t; told++) strip.tell({ ...take.tells[told][1], session: turn + take.tells[told][1].session });
    if (t >= take.ends - 0.6) strip.hide();
    strip.step(dt, t >= (take.from ?? 0) && t < (take.talks ?? 0) ? murmur(t) : { level: 0, hiss: 0 });
    t += dt;
    if (t > take.ends) {
      turn++;
      t = told = 0;
    }
  };
  // The strip has its own clock only where somebody tells it what happens.
  strip.still = true;
  const until = query.get("at");
  if (until) {
    // One moment, always the same.
    Object.assign(window, { to: (at: number) => { while (t < at - 1e-6) go(1 / 60); } });
    (window as unknown as { to: (at: number) => void }).to(Number(until));
  } else every((_, dt) => go(dt));
}

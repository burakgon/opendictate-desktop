// Plays what happens in the right order, and gives everything the time to be seen: the text may be there before the voice
// has come together. Nobody waits for any of this, the text is typed long before.
//
// src-tauri/src/macos/overlay/story.rs is the same for macOS, where there are also buttons to press, and the text flies
// to where it was typed. Whoever changes one changes both.

import type { Mode, Status } from "../lib/api";
import { LEAVES, Voice, type Heard, type Hue, type Mood, type Sheet, type Word } from "./voice";

/** Seconds until the voice has come together, and until all of the words are there: when somebody has to wait anyway, and
 *  when the text is typed already. */
const GATHERS = 0.5;
const READS = 0.66;
const READS_QUICK = 0.38;
/** A long text is only opened when there is time to read it. If it isn't typed after that many seconds, there is. */
const WAITS = 0.35;
/** Seconds until the words are put right. */
const TURNS = 0.24;
/** Seconds the tick is there, and the tick with something to read. */
const TICK = 0.6;
const TICK_SAYS = 1.9;

/** Something to read beside the moon. */
export interface Note {
  mood: Mood;
  title: string;
  detail: string;
}
const say = (mood: Mood, title: string, detail = ""): Note => ({ mood, title, detail });
const line = (t: string | null) => (t ?? "").replace(/\s+/g, " ").trim();

/** What comes next, as soon as what is there has been seen. */
type Next = { does: "words" | "right"; all: Word[] } | { does: "note"; note: Note } | { does: "go" | "done" | "leave" };

const hue = (mode: Mode): Hue => (mode === "command" || mode === "action" ? "blue" : "white");
/** What a command is about, as soon as that is known. */
const task = (s: Status) => {
  if (s.step !== "thinking" || (s.mode !== "action" && s.selection_chars === null)) return null;
  return s.mode === "action" || s.selection_chars ? "Changing the selected text" : "Writing something new";
};

export class Story {
  readonly voice: Voice;
  /** What there is to read. */
  note: Note | null = null;
  /** How to end it. */
  hint: string | null = null;
  /** What there is to read under what somebody told it to do. */
  under: string | null = null;
  /** There is no light, so everything is said in words. */
  plain = false;
  /** Where a recording that failed can be tried again. */
  again = "Try again from the tray menu.";
  /** Of whom all this is told. */
  private session = 0;
  private now = 0;
  /** Until then, what is there has to be seen. */
  private until = 0;
  private next: Next[] = [];
  /** The words are there, or about to be. If they are long, it is waited whether they are typed first. */
  private words = false;
  private waits = false;
  /** The text is typed. So it goes by itself when all is told. */
  private typed = false;
  /** The recording that is running. */
  private talks: number | null = null;
  /** Something that needs its size measured before it can be shown. */
  private measure = false;

  constructor(max: number) {
    this.voice = new Voice(max);
  }

  /** What a status has to say, if it does. */
  private noteOf(s: Status): Note | null {
    const title = line(s.message);
    switch (s.phase) {
      case "cancelled":
        return say("none", title || "Cancelled");
      case "done":
        return title === "Copied to clipboard" ? say("tick", "Copied, ready to paste") : null;
      case "error":
        return say("fails", title || "That didn’t work.", s.retryable ? `What you said is saved. ${this.again}` : "");
      case "notice":
        return say(s.about === "recording" ? "red" : s.about === "error" ? "fails" : "tick", title, line(s.detail));
      default:
        return null;
    }
  }
  /** What it says where there is no light to show it. */
  private plainOf(s: Status): Note | null {
    if (s.phase === "recording") return say("none", s.mode === "command" ? "Say what you want" : "Listening");
    if (s.phase === "processing") return say("none", s.step === "thinking" ? "Thinking" : "Writing it down");
    return s.phase === "done" ? (this.noteOf(s) ?? say("tick", "Inserted")) : null;
  }

  /** Something is still being told that nobody should cut short. */
  private get telling() {
    return this.typed && this.voice.there && !this.voice.leaves;
  }
  private shows(secs: number) {
    this.until = this.now + secs;
  }
  private says(note: Note) {
    this.note = note;
    this.hint = null;
    this.measure = true;
  }
  private fresh(session: number) {
    this.session = Math.max(session, this.session);
    this.note = this.under = null;
    this.next = [];
    this.words = this.typed = this.waits = false;
    this.until = this.now;
  }

  /** Something happened. */
  /** Returns whether it still says something. */
  tell(s: Status): boolean {
    // Words that come after their recording has ended.
    if (s.live?.length && this.talks !== s.session) return false;
    if (s.phase === "recording") this.talks = s.session;
    else if (s.phase !== "notice" && s.session === this.talks) this.talks = null;
    this.takes(s);
    return true;
  }
  private takes(s: Status) {
    const plain = this.plain && s.session >= this.session ? this.plainOf(s) : null;
    if (plain) {
      const same = this.note?.title === plain.title && this.note.mood === plain.mood && !this.voice.leaves;
      this.fresh(s.session);
      if (s.phase === "done") {
        this.next.push({ does: "leave" });
        this.shows(TICK_SAYS);
      }
      if (same) this.note = plain;
      else this.says(plain);
      return;
    }
    const h = hue(s.mode);
    if (s.phase === "recording") {
      if (s.hint !== null || !s.live) this.hint = s.hint;
      // A tap has become a command.
      if (this.voice.doing === "listen" && this.session === s.session && !this.voice.leaves) return this.voice.colour(h, false);
      this.fresh(s.session);
      return this.voice.begin(h);
    }
    // Somebody speaks already, or has spoken since.
    if (s.phase !== "notice" && s.phase !== "error" && s.session < this.session) return;
    if (s.phase === "processing") {
      if (s.step === "transcribing") {
        this.fresh(s.session);
        this.voice.write(h);
        return this.shows(GATHERS);
      }
      const known = (all: Word[]) => {
        if (all.length && !this.words) {
          this.words = true;
          this.next.push({ does: "words", all });
        }
      };
      if (s.step === "polishing" || s.step === "thinking") {
        const told = (this.voice.doing === "write" || this.voice.doing === "words") && s.session === this.session;
        if (!told || this.voice.leaves) {
          // Nobody spoke: something was chosen from the menu.
          this.fresh(s.session);
          this.voice.write(h);
          this.shows(0.1);
        }
        this.voice.colour(h, false);
        this.under = task(s) ?? this.under;
        return known(s.words);
      }
      known(s.words);
      if (s.words.some((w) => w.said !== w.typed)) this.next.push({ does: "right", all: s.words });
      if (this.waits) this.until = this.now;
      this.note = null;
      this.typed = true;
      this.next.push({ does: "go" });
      return;
    }
    const note = this.noteOf(s);
    if (s.phase === "done") {
      this.typed = true;
      this.next.push(note ? { does: "note", note } : { does: "done" }, { does: "leave" });
      return;
    }
    if (!note) return;
    if (s.phase === "notice" && this.telling) {
      this.next = [...this.next.filter((n) => n.does !== "leave"), { does: "note", note }];
      return;
    }
    this.fresh(s.session);
    // What was said before that may still be on its way.
    if (s.phase === "cancelled") this.session = 0;
    this.says(note);
  }

  /** It should go. If the text has just been typed, it goes when all is told. */
  hide() {
    if (this.telling && this.next.length) {
      if (this.next[this.next.length - 1].does !== "leave") this.next.push({ does: "leave" });
      return;
    }
    this.next = [];
    this.measure = false;
    this.voice.leave();
  }

  /** How much room there is needed for what there is to read. */
  measured(wide: number, tall: number) {
    this.measure = false;
    if (this.note) this.voice.note(wide, tall, this.note.mood, this.note.mood === "red" || this.note.mood === "fails" ? "red" : "white");
  }

  /** Returns "measure" when somebody has to say how wide and high is what there is to read: see `measured`. */
  step(dt: number, heard: Heard, sheet: Sheet): "measure" | null {
    this.now += dt;
    this.voice.under.to = this.under && this.voice.star && (this.voice.doing === "words" || this.voice.doing === "right") ? 1 : 0;
    this.voice.step(dt, heard);
    if (this.measure && this.note) return "measure";
    if (!this.voice.there) this.note = null;
    if (this.now < this.until) return null;
    const next = this.next.shift();
    switch (next?.does) {
      case "words": {
        const waited = this.waits;
        this.waits = false;
        if (!this.voice.fits(next.all, sheet)) {
          // It is read where it was typed. The voice goes there as it is.
          if (this.typed) this.next = this.next.filter((n) => n.does !== "right");
          else if (!waited) {
            this.waits = true;
            this.next.unshift(next);
            this.shows(WAITS);
          }
          if (this.typed || !waited) break;
        }
        this.voice.words(next.all, sheet, this.typed);
        this.shows(this.typed ? READS_QUICK : READS);
        break;
      }
      case "right":
        this.voice.right(next.all, sheet);
        this.shows(TURNS);
        break;
      case "go":
        this.voice.go();
        this.shows(LEAVES);
        break;
      case "done":
        this.voice.done();
        this.shows(TICK);
        break;
      case "note":
        this.says(next.note);
        // If it is the last there is, whoever sent it says when it goes.
        this.typed = this.next.length > 0;
        this.shows(TICK_SAYS);
        return "measure";
      case "leave":
        this.voice.leave();
    }
    return null;
  }
}

//! What the light in the strip does, from the key to the text. It is told what happens (somebody
//! talks, the words are there, they are typed) and moves by itself from one to the next.
//!
//! src/strip/voice.ts is the same for Windows and Linux. Whoever changes one changes both.

use crate::{ear::Heard, words::Word};

/// Lines of the moon. Each is two threads of the voice, one in front and one behind.
pub const N: usize = 13;
/// How high the strip is, and how large the moon in it.
pub const H: f32 = 56.0;
pub const R: f32 = 15.5;
const MID: f32 = H / 2.0;
/// Between two words, and between two words of a long text, which is written smaller, over several
/// lines.
const SPACE: f32 = 4.7;
const SPACE_SMALL: f32 = 3.9;
/// How far one of these lines is from the next, how many of them there are to see, and what is above
/// and below them.
const PITCH: f32 = 20.0;
const LINES: usize = 4;
const OVER: f32 = 15.0;
/// More of them are never written. Nobody could read them in that time.
const MOST: usize = 12;
/// How high the line is that can stand under the words.
const UNDER: f32 = 18.0;
/// From the edge to the first letter, and from the last one to the moon.
const PAD: f32 = 25.0;
const GAP: f32 = 11.0;
/// How wide it is while somebody talks.
const WIDE: f32 = 316.0;
/// Where what there is to read begins.
pub const NOTE: f32 = MID + R + 12.0;
/// How far the voice goes in a second.
const PACE: f32 = 104.0;
/// How often it is remembered what was heard, in a second.
const KEPT: f32 = 120.0;
/// Seconds the light takes to go over it once.
const PASS: f32 = 0.95;
/// Seconds until all of it is letters, and until one of them is one: when there is time, and when the
/// text is typed already.
const LETTERS: (f32, f32) = (0.3, 0.26);
const LETTERS_QUICK: (f32, f32) = (0.16, 0.2);
/// Seconds until the text is through the moon.
pub const LEAVES: f32 = 0.4;
/// How many lines of a long text the light reads in a second.
const READS: f32 = 3.4;

/// Something that goes to where it should be like a thing with weight.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
    pub to: f32,
    stiff: f32,
    damp: f32,
}

impl Spring {
    pub const fn new(x: f32, stiff: f32, damp: f32) -> Self {
        Self { x, v: 0.0, to: x, stiff, damp }
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        let n = (dt / 0.006).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            self.v += (self.stiff * (self.to - self.x) - 2.0 * self.damp * self.stiff.sqrt() * self.v) * h;
            self.x += self.v * h;
        }
        self.x
    }

    pub fn jump(&mut self, x: f32) {
        (self.x, self.to, self.v) = (x, x, 0.0);
    }
}

pub fn soft(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
fn hump(x: f32, wide: f32) -> f32 {
    (-(x / wide).powi(2)).exp()
}
/// How far to go towards a goal in `dt` seconds. The greater `k`, the quicker.
fn ease(dt: f32, k: f32) -> f32 {
    1.0 - (-dt * k).exp()
}

/// Where a word is in the sheet of letters: from left to right and the middle of its row, 0 to 1,
/// and how wide it is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Glyphs {
    pub u0: f32,
    pub u1: f32,
    pub v: f32,
    pub w: f32,
}

/// Who writes the letters. `wide` only says how much room a word needs.
pub trait Sheet {
    fn wide(&mut self, word: &str, small: bool) -> f32;
    fn word(&mut self, word: &str, small: bool) -> Glyphs;
}

/// Where nothing can be drawn, no letters are needed.
pub struct Blank;

impl Sheet for Blank {
    fn wide(&mut self, word: &str, _: bool) -> f32 {
        word.chars().count() as f32 * 9.0
    }

    fn word(&mut self, word: &str, small: bool) -> Glyphs {
        Glyphs { w: self.wide(word, small), ..Default::default() }
    }
}

/// How high line `i` of the moon is, from -1 to 1.
fn row(i: usize) -> f32 {
    (i as f32 + 0.5) / N as f32 * 2.0 - 1.0
}
/// How far each line of the moon goes to both sides.
fn moon_line(i: usize) -> f32 {
    (1.0 - row(i).powi(2)).sqrt() * R - 0.6
}
/// The same for the star it turns into when it is told what to do.
fn star_line(i: usize) -> f32 {
    (1.0 - row(i).abs().powf(0.7)).powf(1.0 / 0.7) * R * 1.08
}

struct Piece {
    said: Glyphs,
    typed: Option<Glyphs>,
    /// The same letters, so nothing has to turn into anything.
    same: bool,
    space: f32,
    /// How wide it is, with the space after it.
    w: Spring,
    /// From the one to the other.
    turn: Spring,
    /// The line it stands in.
    line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Nothing,
    /// Somebody talks.
    Listen,
    /// It is being written down.
    Write,
    /// The words are there.
    Words,
    /// They are put right.
    Right,
    /// They go to where they are typed.
    Goes,
    /// The tick.
    Done,
    /// Something is said to whoever looks.
    Note,
}

/// What the moon looks like while something is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    /// A meeting is being recorded.
    Red,
    Asks,
    Fails,
    None,
    Tick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hue {
    White,
    Blue,
    Red,
}

type Tone = [f32; 3];

impl Hue {
    /// The moon and the letters, the threads in front, and those behind.
    fn tones(self) -> [Tone; 3] {
        match self {
            Hue::White => [[1.0; 3]; 3],
            Hue::Blue => [[0.6, 0.75, 1.0], [0.76, 0.85, 1.0], [0.3, 0.52, 0.96]],
            Hue::Red => [[1.0, 0.36, 0.34], [1.0, 0.62, 0.6], [0.9, 0.25, 0.24]],
        }
    }
}

/// A place along the voice or the text, as the graphics card gets it.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Column {
    /// From the middle of the strip, and along the text.
    pub x: f32,
    pub along: f32,
    pub u: f32,
    pub v: f32,
    pub gone: f32,
    /// How far it has become letters, 0 to 1. From 1 to 2 they fall flat.
    pub set: f32,
    pub level: f32,
    pub hiss: f32,
    pub bright: f32,
    /// How far the middle of its line is from the middle of the strip, y down.
    pub y: f32,
}

/// Everything there is to draw at one moment.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub t: f32,
    /// The time of the threads. It can go slower.
    pub flow: f32,
    pub w: f32,
    pub h: f32,
    /// The moon: from the middle of the strip, how far each line is lit and how bright, how much is
    /// seen of what isn't lit, how far it is a tick, and how far it is broken.
    pub moon: (f32, f32),
    /// How far each line of it goes to both sides, and how far it is a star.
    pub arms: [f32; N],
    pub star: f32,
    /// How large the two small stars beside it are, 0 to 1.
    pub sparks: [f32; 2],
    pub lit: [f32; N],
    pub bright: [f32; N],
    pub dark: f32,
    pub tick: f32,
    pub broken: f32,
    pub ink: Tone,
    pub near: Tone,
    pub far: Tone,
    pub loud: f32,
    /// The light a star throws on the glass: how much there is all the time, how far from it the wave
    /// is that runs out now, and how strong that is.
    pub aura: [f32; 3],
    /// The words are written smaller, in several lines, and how much less room there is for the voice
    /// in one of them.
    pub small: bool,
    pub slim: f32,
    /// How much of what is far away goes into the dark, over how many points, and how far from the
    /// edge.
    pub fade: [f32; 3],
    /// How much thinner the voice is far from the moon, and how far that is.
    pub deep: f32,
    pub reach: f32,
    /// How far the voice has come loose from the moon.
    pub apart: f32,
    /// 1: it runs to the left, -1: to the right.
    pub side: f32,
    pub columns: Vec<Column>,
    /// Which of the columns belong together: the voice, or a word.
    pub strips: Vec<(usize, usize)>,
}

pub struct Voice {
    pub t: f32,
    pub doing: Doing,
    /// Less motion: things come and go in their place.
    pub calm: bool,
    /// How wide the strip may be.
    pub max: f32,
    /// Room for something on the left while somebody talks, and how wide the strip has to be for
    /// what stands there.
    pub left: Spring,
    pub need: f32,
    /// How much of the strip is there, 0 to 1.
    pub born: Spring,
    pub w: Spring,
    pub h: Spring,
    /// How far the middle of it is from its place.
    pub x: Spring,
    /// 1: the moon is at the right end, 0: at the left one.
    seat: Spring,
    /// What is said is read from right to left. So the moon is at the left end, and the voice runs to the
    /// right. 1 or -1, and in between it turns round.
    turned: bool,
    side: Spring,
    y: Spring,
    phase: Spring,
    tick: Spring,
    /// Since when it is a tick.
    ticks: Option<f32>,
    broken: Spring,
    mood: Mood,
    /// It turns over: from the moon to the star, and back.
    face: Spring,
    arms: [f32; N],
    /// How far the star has turned while it works.
    spins: f32,
    /// Since when a wave of light runs out of it, and how strong that is.
    wave: f32,
    strong: f32,
    aura: Spring,
    loud: f32,
    /// Seconds without a word.
    pub silent: f32,
    flow: f32,
    quick: f32,
    since: f32,
    /// When the voice began, when it was heard last, and when nobody listened any more.
    from: Option<f32>,
    till: f32,
    stopped: f32,
    level: Spring,
    hiss: Spring,
    /// What was heard, each with all that came before it: so a mean is quickly made.
    was: Vec<(f64, f64)>,
    rest: f32,
    last: Heard,
    lit: [f32; N],
    bright: [f32; N],
    pieces: Vec<Piece>,
    /// A long text is written smaller, in several lines. They come out of the one the voice was.
    small: bool,
    lines: usize,
    open: Spring,
    /// Which of them is the first to be seen, and since when they are read.
    first: Spring,
    read: f32,
    /// There is something to read under the words, and that is how wide it is.
    pub under: Spring,
    pub room: f32,
    /// The text is typed already, so the letters are quick.
    quickly: bool,
    /// How much of the text has gone.
    pulled: f32,
    /// All of it went through the moon, so nothing of the voice is left.
    spent: bool,
    apart: f32,
    /// The voice goes as it is, without having been words: how long it is.
    bare: Option<f32>,
    /// How much of the voice and the words is seen. When it is called off, they fade.
    seen: Spring,
    tones: [[Spring; 3]; 3],
}

impl Voice {
    pub fn new(max: f32) -> Self {
        Self {
            t: 0.0,
            doing: Doing::Nothing,
            calm: false,
            max,
            left: Spring::new(0.0, 130.0, 1.0),
            need: 0.0,
            born: Spring::new(0.0, 420.0, 0.72),
            w: Spring::new(H, 210.0, 0.86),
            h: Spring::new(H, 260.0, 1.0),
            x: Spring::new(0.0, 190.0, 0.95),
            seat: Spring::new(1.0, 170.0, 0.95),
            turned: false,
            side: Spring::new(1.0, 170.0, 1.0),
            y: Spring::new(42.0, 150.0, 0.74),
            phase: Spring::new(1.0, 26.0, 1.0),
            tick: Spring::new(0.0, 260.0, 1.0),
            ticks: None,
            broken: Spring::new(0.0, 300.0, 0.5),
            mood: Mood::None,
            face: Spring::new(0.0, 95.0, 0.78),
            arms: std::array::from_fn(moon_line),
            spins: 0.0,
            wave: 9.0,
            strong: 0.0,
            aura: Spring::new(0.0, 60.0, 1.0),
            loud: 0.0,
            silent: 9.0,
            flow: 0.0,
            quick: 1.0,
            since: 0.0,
            from: None,
            till: 0.0,
            stopped: 0.0,
            level: Spring::new(0.0, 1500.0, 0.9),
            hiss: Spring::new(0.0, 900.0, 1.0),
            was: vec![(0.0, 0.0)],
            rest: 0.0,
            last: Heard::default(),
            lit: [1.0; N],
            bright: [1.0; N],
            pieces: vec![],
            small: false,
            lines: 1,
            open: Spring::new(0.0, 230.0, 0.92),
            first: Spring::new(0.0, 60.0, 1.0),
            read: 0.0,
            under: Spring::new(0.0, 230.0, 0.92),
            room: 0.0,
            quickly: false,
            pulled: 0.0,
            spent: false,
            apart: 0.0,
            bare: None,
            seen: Spring::new(1.0, 120.0, 1.0),
            tones: Hue::White.tones().map(|c| c.map(|x| Spring::new(x, 120.0, 1.0))),
        }
    }

    fn set(&mut self, d: Doing) {
        self.doing = d;
        self.since = self.t;
    }

    /// Seconds since it does what it does.
    pub fn own(&self) -> f32 {
        self.t - self.since
    }

    /// Whether there is something to be seen.
    pub fn there(&self) -> bool {
        self.born.to > 0.0 || self.born.x > 0.004
    }

    /// Whether it is about to go.
    pub fn leaves(&self) -> bool {
        self.born.to == 0.0
    }

    /// Whether it is a star, or about to be.
    pub fn star(&self) -> bool {
        self.face.to > 0.0
    }

    /// Whether somebody has said something.
    pub fn heard(&self) -> bool {
        self.from.is_some()
    }

    /// How far the words stay away from the moon. A star has longer points.
    fn gap(&self) -> f32 {
        GAP + 5.0 * self.aura.x.clamp(0.0, 1.0)
    }

    /// Where the words begin, from the left end of the strip.
    pub fn begins(&self) -> f32 {
        self.w.x - MID - R - self.gap() - self.text()
    }

    /// How far the line under the words is from the middle, y down.
    pub fn below(&self) -> f32 {
        self.shown() as f32 * PITCH / 2.0 + 1.0
    }

    /// Blue is the star.
    pub fn colour(&mut self, h: Hue, now: bool) {
        for (tone, to) in self.tones.iter_mut().flatten().zip(h.tones().into_iter().flatten()) {
            if now {
                tone.jump(to);
            } else {
                tone.to = to;
            }
        }
        self.turns(h == Hue::Blue, now);
    }

    /// It is told what to do, so it is a star. Or it writes down what it hears, and is the moon.
    fn turns(&mut self, star: bool, now: bool) {
        if star && !self.star() && !self.calm {
            self.waves(1.0);
        }
        self.face.to = if star { 1.0 } else { 0.0 };
        self.aura.to = self.face.to;
        if now || self.calm {
            self.face.jump(self.face.to);
            self.aura.jump(self.aura.to);
        }
    }

    fn waves(&mut self, strong: f32) {
        (self.wave, self.strong) = (0.0, strong);
    }

    fn comes(&mut self) {
        if self.born.to == 1.0 && self.born.x > 0.5 {
            return;
        }
        self.born.to = 1.0;
        self.w.jump(H);
        self.h.jump(H);
        self.x.jump(0.0);
        self.y.jump(if self.calm { 0.0 } else { 42.0 });
        self.y.to = 0.0;
        self.phase.jump(1.0);
        self.tick.jump(0.0);
        self.broken.jump(0.0);
        self.lit = [1.0; N];
        self.bright = [1.0; N];
        self.face.jump(0.0);
        self.aura.jump(0.0);
        self.wave = 9.0;
    }

    fn forget(&mut self) {
        self.was.clear();
        self.was.push((0.0, 0.0));
        self.rest = 0.0;
    }

    /// The key was pressed.
    pub fn begin(&mut self, h: Hue) {
        let fresh = !self.there();
        self.comes();
        self.t = 0.0;
        self.ticks = None;
        self.x.to = 0.0;
        self.h.to = H;
        self.set(Doing::Listen);
        self.colour(h, fresh);
        self.forget();
        self.from = None;
        self.silent = 9.0;
        self.pieces.clear();
        self.pulled = 0.0;
        self.spent = false;
        self.bare = None;
        self.single();
        self.seen.jump(1.0);
        self.broken.to = 0.0;
        self.tick.to = 0.0;
        self.sits(fresh);
    }

    /// Whether what is said is read from right to left. It stays so for the next time.
    pub fn turn(&mut self, left: bool) {
        if self.turned != left {
            self.turned = left;
            self.sits(false);
        }
    }

    pub fn turned(&self) -> bool {
        self.turned
    }

    /// The moon goes to the end where it listens and writes.
    fn sits(&mut self, now: bool) {
        (self.seat.to, self.side.to) = if self.turned { (0.0, -1.0) } else { (1.0, 1.0) };
        if now || self.calm {
            self.seat.jump(self.seat.to);
            self.side.jump(self.side.to);
        }
    }

    /// Nobody talks any more. What was said is written down. Or it is written down once more, or
    /// there was nothing said.
    pub fn write(&mut self, h: Hue) {
        let fresh = !self.there();
        if self.doing == Doing::Listen {
            self.stopped = self.t;
        } else if fresh || self.mood != Mood::Fails {
            self.forget();
            (self.from, self.till, self.stopped) = (Some(self.t), self.t, self.t);
            self.w.to = H;
        }
        self.comes();
        self.sits(fresh);
        self.h.to = H;
        self.seen.to = 1.0;
        self.broken.to = 0.0;
        self.mood = Mood::None;
        self.pieces.clear();
        self.spent = false;
        self.bare = None;
        self.single();
        self.colour(h, fresh);
        self.set(Doing::Write);
    }

    fn single(&mut self) {
        (self.small, self.lines, self.room) = (false, 1, 0.0);
        self.open.jump(0.0);
        self.first.jump(0.0);
        self.under.to = 0.0;
    }

    /// How many lines there are to see.
    fn shown(&self) -> usize {
        self.lines.min(if self.under.to > 0.0 { LINES - 1 } else { LINES })
    }

    /// How much room there is for a line of words.
    fn most(&self) -> f32 {
        self.max - PAD - self.gap() - R - MID
    }

    /// Whether it is short enough for one line.
    pub fn fits(&self, all: &[Word], sheet: &mut dyn Sheet) -> bool {
        let mut long = 0.0;
        all.iter().all(|x| {
            long += sheet.wide(&x.said, false) + if x.tight { 0.0 } else { SPACE };
            long - SPACE <= self.most()
        })
    }

    /// What was said. If it is typed already, it is `quick`.
    pub fn words(&mut self, all: &[Word], sheet: &mut dyn Sheet, quick: bool) {
        let small = !self.fits(all, sheet);
        let space = |x: &Word| if x.tight { 0.0 } else if small { SPACE_SMALL } else { SPACE };
        // What is put right is hardly ever longer, but it can be.
        let mut room = self.most() * 0.97;
        if small {
            // Two lines are about as long as each other, so that no word stands alone.
            let mut long = 0.0;
            let two = all.iter().all(|x| {
                long += sheet.wide(&x.said, true) + space(x);
                long < room * 1.8
            });
            if two {
                room = room.min(long * 0.54 + 24.0);
            }
        }
        let (mut line, mut at) = (0, 0.0);
        self.pieces.clear();
        for x in all {
            let (wide, space) = (sheet.wide(&x.said, small), space(x));
            if small && at > 0.0 && at + wide > room {
                (line, at) = (line + 1, 0.0);
            }
            if line == MOST {
                break;
            }
            at += wide + space;
            let said = sheet.word(&x.said, small);
            self.pieces.push(Piece { said, typed: Some(said), same: true, space, w: Spring::new(wide + space, 260.0, 1.0), turn: Spring::new(0.0, 520.0, 1.0), line });
        }
        self.single();
        if small {
            (self.small, self.lines) = (true, (line + 1).min(MOST));
            self.open.to = 1.0;
        }
        // Words that are read from right to left never come here.
        self.turn(false);
        self.quickly = quick;
        self.pulled = 0.0;
        self.read = self.t + 0.7;
        self.set(Doing::Words);
    }

    /// They are put right.
    pub fn right(&mut self, all: &[Word], sheet: &mut dyn Sheet) {
        for (p, x) in self.pieces.iter_mut().zip(all) {
            p.same = x.said == x.typed;
            p.typed = if p.same { Some(p.said) } else { (!x.typed.is_empty()).then(|| sheet.word(&x.typed, self.small)) };
            p.turn.to = 1.0;
        }
        self.set(Doing::Right);
    }

    pub fn go(&mut self) {
        self.spent = true;
        self.pulled = 0.0;
        self.bare = self.pieces.is_empty().then(|| (self.w.x - MID - 15.0 - R - self.gap()).max(0.0));
        self.under.to = 0.0;
        self.set(Doing::Goes);
    }

    pub fn done(&mut self) {
        // While the text runs through the moon, it is done when all of it is through.
        if !matches!(self.doing, Doing::Done | Doing::Goes) {
            self.set(Doing::Done);
        }
    }

    /// Something to say: the moon goes to the left, and `wide` points of words come after it.
    /// `tall` is how high the strip has to be for them.
    pub fn note(&mut self, wide: f32, tall: f32, mood: Mood, h: Hue) {
        let fresh = !self.there();
        // What went through the moon is gone.
        if matches!(self.doing, Doing::Goes | Doing::Done) {
            self.pieces.clear();
        }
        self.comes();
        if fresh {
            self.seat.jump(0.0);
            self.h.jump(tall.max(H));
        }
        self.seat.to = 0.0;
        self.mood = mood;
        self.colour(h, fresh);
        self.w.to = NOTE + wide;
        self.h.to = tall.max(H);
        self.x.to = 0.0;
        self.seen.to = 0.0;
        self.broken.to = if mood == Mood::Fails { 1.0 } else { 0.0 };
        self.set(Doing::Note);
    }

    /// It goes.
    pub fn leave(&mut self) {
        self.born.to = 0.0;
        self.born.v = 0.0;
        self.y.to = if self.calm { 0.0 } else { 30.0 };
    }

    /// How long each line is.
    fn long(&self) -> [f32; MOST] {
        let mut long = [0.0; MOST];
        for (i, p) in self.pieces.iter().enumerate() {
            let last = self.pieces.get(i + 1).is_none_or(|next| next.line != p.line);
            long[p.line] += p.w.x - if last { p.space } else { 0.0 };
        }
        long
    }

    fn text(&self) -> f32 {
        if self.pieces.is_empty() {
            return self.bare.unwrap_or(0.0);
        }
        self.long().into_iter().fold(self.room, f32::max)
    }

    /// At which line the light is while it reads. It begins again after the last.
    fn reading(&self) -> f32 {
        let at = (self.t - self.read).max(0.0) * READS;
        // Of a text that is longer than what is to be seen, only the end is read again.
        let (last, again) = (self.lines as f32 + 0.6, self.shown() as f32 + 1.0);
        if at < last { at - 0.3 } else { last - again + (at - last) % again - 0.3 }
    }

    /// How large one of the small stars is. They twinkle, the one after the other.
    fn spark(&self, after: f32) -> f32 {
        let there = soft((self.face.x - 0.7) * 3.4) * (1.0 - soft(self.tick.x * 3.0));
        if self.calm {
            return there;
        }
        let at = (self.t * 0.42 + after).fract();
        there * (0.62 + 0.38 * (at * std::f32::consts::TAU).sin() - 0.9 * hump(at - 0.75, 0.09)).clamp(0.0, 1.0)
    }

    pub fn step(&mut self, dt: f32, now: Heard) {
        self.t += dt;
        let listens = self.doing == Doing::Listen;
        self.level.to = if listens { now.level } else { 0.0 };
        // Quick to rise, and slower to fall, so that a word ends in a point and not in a wall.
        self.level.stiff = if self.level.to > self.level.x { 1500.0 } else { 380.0 };
        self.hiss.to = if listens { now.hiss } else { 0.0 };
        let l = self.level.step(dt).max(0.0);
        let hiss = self.hiss.step(dt).max(0.0);
        if listens {
            // As often as the screen draws, but kept in even steps.
            let n = (self.rest + dt * KEPT).floor();
            self.rest += dt * KEPT - n;
            for i in 1..=n as usize {
                let k = i as f32 / n;
                let (a, b) = self.was[self.was.len() - 1];
                self.was.push((a + f64::from(mix(self.last.level, l, k)), b + f64::from(mix(self.last.hiss, hiss, k))));
            }
            if l > 0.05 {
                self.from = self.from.or(Some(self.t));
                self.till = self.t + 0.1;
            }
        }
        self.last = Heard { level: l, hiss };
        let heard = if self.doing == Doing::Goes { 0.5 } else { l };
        self.loud += (heard - self.loud) * ease(dt, if heard > self.loud { 34.0 } else { 9.0 });
        self.silent = if l < 0.05 { self.silent + dt } else { 0.0 };
        // While it is written down, the threads hold their breath.
        let pace = match self.doing {
            _ if self.calm => 0.12,
            Doing::Write => 0.16,
            Doing::Goes => 3.4,
            _ => 1.0,
        };
        self.quick += (pace - self.quick) * ease(dt, if self.doing == Doing::Goes { 20.0 } else { 7.0 });
        self.flow += dt * self.quick;
        let spelt = matches!(self.doing, Doing::Words | Doing::Right);
        let works = spelt || self.doing == Doing::Write;
        if spelt {
            let shown = self.shown();
            self.first.to = self.first.to.max((self.reading() - 1.7).clamp(0.0, (self.lines - shown) as f32));
            let lines = if self.lines > 1 { shown as f32 * PITCH + OVER * 2.0 } else { 0.0 };
            self.h.to = (lines + if self.under.to > 0.0 { UNDER } else { 0.0 }).max(H);
        }
        // While it works out what to do, it turns, and one wave of light follows the other.
        let turns = self.star() && works && !self.calm;
        self.wave += dt;
        if turns && self.wave > 1.15 {
            self.waves(0.8);
        }
        self.spins = match self.spins {
            at if turns => (at + dt * 0.62).fract(),
            at if at > 0.0 && at + dt * 1.6 < 1.0 => at + dt * 1.6,
            _ => 0.0,
        };
        for s in [
            &mut self.left,
            &mut self.x,
            &mut self.h,
            &mut self.born,
            &mut self.y,
            &mut self.seat,
            &mut self.side,
            &mut self.broken,
            &mut self.seen,
            &mut self.face,
            &mut self.aura,
            &mut self.open,
            &mut self.first,
            &mut self.under,
        ] {
            s.step(dt);
        }
        let over = ((self.face.x * std::f32::consts::PI).cos() * (self.spins * std::f32::consts::PI).cos()).abs();
        let star = self.face.x >= 0.5;
        for (i, arm) in self.arms.iter_mut().enumerate() {
            *arm = (over * if star { star_line(i) * (1.0 + 0.14 * self.loud) } else { moon_line(i) }).max(0.02);
        }
        for s in self.tones.iter_mut().flatten() {
            s.step(dt);
        }
        if self.born.to == 0.0 && self.born.x < 0.004 {
            self.born.jump(0.0);
            self.doing = Doing::Nothing;
        }
        for p in &mut self.pieces {
            if p.turn.x > if p.typed.is_some() { 0.4 } else { 0.72 } {
                p.w.to = p.typed.map_or(0.0, |g| g.w + p.space);
            }
            p.w.step(dt);
            if p.w.to == 0.0 && p.w.x < 0.7 && p.turn.to > 0.0 {
                p.w.jump(0.0);
            }
            p.turn.step(dt);
        }
        // How wide the strip is.
        let long = self.text();
        let own = self.own();
        match self.doing {
            Doing::Listen => {
                let talks = self.from.map_or(H, |from| (H + 20.0 + (self.t - from) * PACE * 1.12).clamp(H, WIDE));
                self.w.to = talks.max(self.need).min(self.max);
            }
            Doing::Words | Doing::Right => self.w.to = (PAD + long + self.gap() + R + MID).clamp(H, self.max),
            Doing::Done => self.w.to = H,
            _ => {}
        }
        if self.doing == Doing::Goes {
            let k = ((own - 0.07) / (LEAVES - 0.07)).clamp(0.0, 1.0);
            let all = long + self.gap() + R + 4.0;
            self.pulled = all * k * k * (1.6 - 0.6 * k);
            let left = (all - self.pulled).max(0.0);
            // The moon stands still, the text runs through it.
            let at = self.x.x + self.moon();
            self.w.jump(self.w.x.min((PAD * soft(left / 60.0) + left + MID).max(H)));
            self.x.jump(at - self.moon());
            // Several lines run into it one beside the other, and only then there is no need for the
            // room.
            if own > 0.13 {
                self.h.to = H;
            }
            if k >= 1.0 {
                self.set(Doing::Done);
            }
        } else {
            self.w.step(dt);
        }
        let own = self.own();
        let d = self.doing;
        let ticks = (d == Doing::Done && own > 0.07) || (d == Doing::Note && self.mood == Mood::Tick);
        self.ticks = if ticks { self.ticks.or(Some(self.t)) } else { None };
        self.tick.to = if ticks { 1.0 } else { 0.0 };
        self.tick.step(dt);
        // The moon is full while it hears somebody, and wanes when it hears nothing.
        self.phase.to = match d {
            Doing::Listen if self.silent > 0.8 && self.t > 1.3 => 0.56,
            Doing::Note if self.mood == Mood::None => 0.0,
            _ => 1.0,
        };
        self.phase.step(dt);
        let breathes = d == Doing::Note && matches!(self.mood, Mood::Red | Mood::Asks);
        // The voice comes out of the lines of the moon. A star keeps its points, and the voice stands
        // beside it.
        if d != Doing::Note {
            self.apart += (if works || self.star() { 1.0 } else { 0.0 } - self.apart) * ease(dt, 16.0);
        }
        for i in 0..N {
            let at = i as f32;
            let goal = match self.ticks {
                Some(since) => 1.0 - soft((self.t - since - at * 0.006) / 0.13),
                None if breathes => self.phase.x * (0.6 + 0.4 * (self.t * 1.1 + at / N as f32 * 2.2).sin().powi(2)),
                None => self.phase.x,
            };
            self.lit[i] += (goal - self.lit[i]) * ease(dt, if breathes { 9.0 } else { 60.0 });
            // The light that went over the voice arrives.
            let to = if works { 0.4 + 0.6 * hump((own / PASS).fract() * 1.5 - 1.14 - at / (N - 1) as f32 * 0.12, 0.11) } else { 1.0 };
            self.bright[i] += (to - self.bright[i]) * ease(dt, 22.0);
        }
    }

    /// What was heard around a moment, as a mean over `wide` seconds to both sides.
    fn at(&self, t: f32, wide: f32) -> Heard {
        let n = (self.was.len() - 1) as f32;
        // The newest moment is not whole yet. While somebody talks, the one before it counts.
        let mid = if wide > 0.0 { t * KEPT } else { (t * KEPT).min(n - 0.5) };
        let x0 = (mid - wide * KEPT - 0.5).clamp(0.0, n);
        let x1 = (mid + wide * KEPT + 0.5).clamp(0.0, n);
        if t < -wide || x1 - x0 < 0.001 || t * KEPT > n + 1.0 {
            return Heard::default();
        }
        let up_to = |x: f32| {
            let i = (x as usize).min(self.was.len() - 1);
            let (a, b) = (self.was[i], self.was[(i + 1).min(self.was.len() - 1)]);
            let k = f64::from(x - i as f32);
            (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
        };
        let (a, b) = (up_to(x0), up_to(x1));
        let all = 2.0 * wide * KEPT + 1.0;
        Heard {
            level: ((b.0 - a.0) as f32 / all * (1.0 + (wide * 3.0).min(0.25))).min(1.0),
            hiss: (b.1 - a.1) as f32 / all * if wide > 0.0 { 0.5 } else { 1.0 },
        }
    }

    /// Where the moon is, from the middle of the strip.
    pub fn moon(&self) -> f32 {
        mix(-1.0, 1.0, self.seat.x) * (self.w.x / 2.0 - MID)
    }

    /// Everything there is to draw right now.
    pub fn scene(&self, out: &mut Scene) {
        let own = self.own();
        let d = self.doing;
        let moon = self.moon();
        // From the moon to the other end.
        let from = R * 0.6;
        let long = (self.w.x - MID - 15.0).max(8.0);
        // While somebody talks, it runs. Then all of it comes together between the two ends.
        let live = d == Doing::Listen;
        let till = self.till.min(self.stopped);
        let all = (till - self.from.unwrap_or(till) + 0.05).max(0.4);
        let near = R + self.gap();
        let span = (long - near).max(60.0);
        let k = if live { 0.0 } else { soft(if d == Doing::Write { own / if self.calm { 0.01 } else { 0.5 } } else { 1.0 }) };
        let rate = if live { PACE } else { mix(PACE.ln(), ((span - 6.0) / all).max(1.0).ln(), k).exp() };
        let text = self.text();
        let small = self.small;
        // What was said, all of it between the two ends, but not the silence after it. It closes
        // there, although somebody may have stopped in the middle of a word.
        let whole = |dx: f32| {
            let past = dx - mix(from, near, k);
            let h = self.at(mix(self.stopped, till, k) - past / rate, 3.6 / rate * k);
            let closes = if d == Doing::Goes { 1.0 } else { self.apart };
            Heard { level: h.level * mix(1.0, soft(past / 30.0), closes), ..h }
        };
        let heard = |dx: f32| -> Heard {
            if live {
                let h = self.at(self.t - (dx - from).max(0.0) / rate, 0.0);
                return Heard { level: h.level * mix(1.0, soft((dx - R * 1.45) / 34.0), self.apart), ..h };
            }
            if d == Doing::Goes {
                let level = (0.3 + 0.12 * (dx * 0.06 + own * 26.0).sin()) * soft((near + text - self.pulled - dx) / 34.0);
                let was = if self.bare.is_some() { whole(dx + self.pulled) } else { Heard { level, hiss: 0.0 } };
                return Heard { level: mix(was.level, level, soft(own / 0.2)), hiss: 0.0 };
            }
            whole(dx)
        };
        // The same for a line of words that ends at `head`. What runs to the moon closes there. Of
        // several lines, each is what was said while it was spoken.
        let lined = |n: usize, dx: f32, head: f32| -> Heard {
            if d == Doing::Goes || !small {
                let closes = mix(soft((dx - head) / 26.0), 1.0, soft((R + 12.0 - head) / 20.0));
                return Heard { level: heard(dx).level * closes, hiss: 0.0 };
            }
            let p = 1.0 - (dx - near) / text.max(1.0);
            let h = self.at(till - all * (1.0 - (n as f32 + p) / self.lines as f32), 0.05);
            Heard { level: h.level * soft(p / 0.05) * soft((dx - head) / 26.0), hiss: 0.0 }
        };
        // How bright each place is, 0 at the far end and 1 at the moon.
        let over = |at: f32, p: f32| hump(p - ((at / PASS).rem_euclid(1.0) * 1.5 - 0.2), 0.13);
        let (run, closes) = if self.quickly { LETTERS_QUICK } else { LETTERS };
        let lights = |p: f32| match d {
            Doing::Write => mix(1.0, 0.34 + 0.86 * over(own, p), soft(own / 0.25)),
            Doing::Words if own < 0.75 => 1.0 + 0.9 * hump(own - p * run - closes - 0.04, 0.13),
            Doing::Words => mix(1.0, 0.6 + 0.55 * over(own - 0.75, p), soft((own - 0.75) / 0.25)),
            _ => 1.0,
        };
        let dim = 1.0 - self.seen.x.clamp(0.0, 1.0);
        let side = if self.side.x < 0.0 { -1.0 } else { 1.0 };
        let round = self.side.x.abs().min(1.0);
        // A place at `dx`, at that height in the strip, with its own light and its own voice if it has
        // one.
        let seen = |dx: f32, gone: f32| 1.0 - (1.0 - gone) * (1.0 - dim) * round * soft(dx / 5.0);
        let put = |dx: f32, along: f32, gone: f32, set: f32| {
            let h = heard(dx);
            Column { x: moon - dx * side, along, gone: seen(dx, gone), set, level: h.level, hiss: h.hiss, bright: lights(1.0 - (dx - near) / span), ..Default::default() }
        };
        let sets = |dx: f32, line: usize| match d {
            Doing::Listen | Doing::Write | Doing::Done => 0.0,
            Doing::Words if self.calm => soft(own / 0.25),
            Doing::Words => soft((own - (1.0 - (dx - near) / span) * run - line as f32 * 0.07) / closes),
            // From the moon on they are threads again.
            Doing::Goes if self.calm => 1.0,
            Doing::Goes => 1.0 - soft((own - (dx - near).max(0.0) / span * 0.17) / 0.17),
            _ => 1.0,
        };
        out.columns.clear();
        out.strips.clear();
        let mut each: Vec<Column> = std::mem::take(&mut out.columns);
        let mut strips = std::mem::take(&mut out.strips);
        let mut ends = |each: &Vec<Column>, begun: usize| {
            if each.len() - begun > 1 {
                strips.push((begun, each.len() - begun));
            }
        };
        // The voice itself, as far as there are no letters. Where they stand in several lines, it
        // opens and is gone.
        let begins = if self.pieces.is_empty() || small { 0.0 } else { near + text };
        let voice = match d {
            Doing::Listen | Doing::Write => true,
            Doing::Note => self.pieces.is_empty(),
            Doing::Words if small => own < 0.3,
            Doing::Words => begins < long,
            _ => false,
        };
        if dim < 0.99 && !self.spent && voice {
            let n = ((long - begins) / 2.4).ceil().max(2.0);
            let begun = each.len();
            for i in 0..=n as usize {
                let dx = begins + (long - begins) * i as f32 / n;
                // What is longer than the words closes like them, and is gone.
                let set = if small { soft(own / 0.3) } else { sets(dx, 0) };
                each.push(put(dx, -dx, if small { 0.0 } else { set }, set));
            }
            ends(&each, begun);
        }
        if d == Doing::Goes && !self.calm {
            // Between the moon and the text it is a ribbon already.
            let to = (near - self.pulled).max(0.0);
            let last = if self.pieces.is_empty() { 0.0 } else { sets(to, 0) };
            if let Some(long) = self.bare {
                let long = near + long - self.pulled;
                if long > 1.0 {
                    let begun = each.len();
                    let n = (long / 3.0).ceil().max(2.0);
                    for i in 0..=n as usize {
                        let dx = long * i as f32 / n;
                        each.push(put(dx, -dx - self.pulled, 0.0, 0.0));
                    }
                    ends(&each, begun);
                }
            } else if to > 1.0 {
                let begun = each.len();
                for i in 0..16 {
                    let dx = to * i as f32 / 15.0;
                    each.push(put(dx, -dx, 1.0 - soft(own / 0.1), last * soft((dx - 8.0) / (to - 8.0).max(1.0))));
                }
                ends(&each, begun);
            }
        }
        // The words, line by line, and in each of them from the last to the first.
        if dim < 0.99 && d != Doing::Done {
            let (lengths, reading, shown) = (self.long(), self.reading(), self.shown() as f32);
            let fades = if d == Doing::Goes && self.calm { soft(own / 0.2) } else { 0.0 };
            let (mut dx, mut now) = (0.0, usize::MAX);
            for p in self.pieces.iter().rev() {
                let last = p.line != now;
                now = p.line;
                let head = near + text - lengths[now] - self.pulled;
                if last {
                    dx = head;
                }
                let at = dx;
                let wide = p.w.x - if last { p.space } else { 0.0 };
                dx += wide;
                // Several lines come out of the one there was. Above the first and below the last that
                // are seen, they fade.
                let seat = now as f32 - self.first.x;
                let y = if small { (seat - (shown - 1.0) / 2.0) * PITCH * self.open.x } else { 0.0 } - self.under.x * UNDER / 2.0;
                let out = if small { soft((-seat).max(seat - shown + 1.0) * 1.4) } else { 0.0 };
                if at >= long + 40.0 || at + wide <= -10.0 || wide <= 0.05 || out > 0.99 {
                    continue;
                }
                let turn = p.turn.x;
                let both: [Option<(Glyphs, f32)>; 2] = match p.typed {
                    _ if p.same => [Some((p.said, 0.0)), None],
                    Some(typed) => [Some((p.said, turn)), Some((typed, 1.0 - turn))],
                    None => [Some((p.said, soft((turn - 0.5) / 0.48))), None],
                };
                // Where a word was left out, there is still room between the others. The threads run on
                // through it, without letters.
                let empty = d == Doing::Goes && p.typed.is_none();
                for (g, gone) in both.into_iter().flatten() {
                    if gone > 0.995 && !empty {
                        continue;
                    }
                    let step = (g.u1 - g.u0) / g.w.max(0.1);
                    // The space behind it belongs to it, so that the threads never break.
                    let n = (wide / 3.0).ceil().max(2.0);
                    let begun = each.len();
                    for j in 0..=n as usize {
                        let px = wide * j as f32 / n;
                        let here = at + wide - px;
                        let set = sets(here, now);
                        let hides = 1.0 - (1.0 - out) * if small && d == Doing::Words { soft((own - now as f32 * 0.05) / 0.2) } else { 1.0 };
                        let gone = if empty { fades } else { gone.max(fades) };
                        let mut c = put(here, -here - self.pulled, 1.0 - (1.0 - gone) * (1.0 - hides), set);
                        c.u = if empty { g.u0 - step * 3.0 } else { g.u0 + step * px };
                        c.v = g.v;
                        if p.typed.is_none() && !empty {
                            c.set = set * (1.0 + turn.clamp(0.0, 1.0));
                        }
                        if small || head > near + 1.0 || d == Doing::Goes {
                            let h = lined(now, here, head);
                            (c.level, c.hiss) = (h.level, h.hiss);
                        }
                        if small && d != Doing::Goes {
                            // The light reads one line after the other.
                            let read = now as f32 + 1.0 - (here - near) / text.max(1.0) - reading;
                            c.bright = mix(1.0, 0.62 + 0.6 * hump(read, 0.42), soft((self.t - self.read) / 0.3));
                        }
                        // On their way to the moon, the lines come together.
                        c.y = if small && d == Doing::Goes { y * soft((here - R * 0.9) / 96.0) * (1.0 - soft((own - 0.2) / 0.18)) } else { y };
                        each.push(c);
                    }
                    ends(&each, begun);
                }
            }
        }
        (out.columns, out.strips) = (each, strips);

        let fuller = if self.pieces.is_empty() { 0.0 } else { soft((near + text - self.pulled - (self.w.x - MID - PAD) - 2.0) / 24.0) };
        let early = live || d == Doing::Write || (d == Doing::Note && self.pieces.is_empty());
        let [ink, a, b] = self.tones.map(|c| c.map(|s| s.x));
        // The time has its place as soon as there is room for it.
        let left = self.left.x * soft((self.w.x - 120.0) / 70.0);
        let dusk = ((self.w.x - left - H) * 0.55).clamp(24.0, 104.0);
        (out.t, out.flow, out.w, out.h) = (self.t, self.flow, self.w.x, self.h.x);
        out.moon = (moon, self.y.x);
        (out.arms, out.star) = (self.arms, soft((self.face.x - 0.5) * 2.4));
        out.sparks = [self.spark(0.0), self.spark(0.47)];
        (out.lit, out.bright) = (self.lit, self.bright);
        out.dark = 0.13 * (1.0 - soft(self.tick.x * 3.0));
        out.tick = self.tick.x.clamp(0.0, 1.0);
        out.broken = self.broken.x;
        (out.ink, out.near, out.far) = (ink, a, b);
        out.loud = self.loud;
        out.aura = [self.aura.x.clamp(0.0, 1.2), self.wave * 640.0, self.strong * (-self.wave * 2.1).exp()];
        (out.small, out.slim) = (small, if small { mix(1.0, 0.44, self.open.x.clamp(0.0, 1.0)) } else { 1.0 });
        out.fade = if early { [1.0, mix(dusk, 12.0, k), mix(14.0 + left, 14.0, k)] } else { [fuller, 66.0, 14.0] };
        out.deep = if live { 0.35 } else { mix(0.35, 0.1, k) };
        out.reach = long;
        out.apart = self.apart;
        out.side = side;
    }
}

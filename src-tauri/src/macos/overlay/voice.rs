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
/// Between two words.
const SPACE: f32 = 4.7;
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
/// Seconds the light takes to go over it once, and seconds until all of it is letters.
const PASS: f32 = 0.95;
const RUN: f32 = 0.3;
/// Seconds until the text is through the moon.
pub const LEAVES: f32 = 0.4;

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
            Hue::Blue => [[0.49, 0.67, 1.0], [0.7, 0.81, 1.0], [0.24, 0.49, 0.96]],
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
    pub rest: f32,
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
    pub lit: [f32; N],
    pub bright: [f32; N],
    pub dark: f32,
    pub tick: f32,
    pub broken: f32,
    pub ink: Tone,
    pub near: Tone,
    pub far: Tone,
    pub loud: f32,
    /// How much of what is far away goes into the dark, over how many points, and how far from the
    /// edge.
    pub fade: [f32; 3],
    /// How much thinner the voice is far from the moon, and how far that is.
    pub deep: f32,
    pub reach: f32,
    /// How far the voice has come loose from the moon.
    pub apart: f32,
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
    y: Spring,
    phase: Spring,
    tick: Spring,
    /// Since when it is a tick.
    ticks: Option<f32>,
    broken: Spring,
    mood: Mood,
    loud: f32,
    /// Seconds without a word.
    pub silent: f32,
    flow: f32,
    quick: f32,
    since: f32,
    /// When the voice began and ended.
    from: Option<f32>,
    till: f32,
    level: Spring,
    hiss: Spring,
    /// What was heard, each with all that came before it: so a mean is quickly made.
    was: Vec<(f64, f64)>,
    rest: f32,
    last: Heard,
    lit: [f32; N],
    bright: [f32; N],
    pieces: Vec<Piece>,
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
            y: Spring::new(42.0, 150.0, 0.74),
            phase: Spring::new(1.0, 26.0, 1.0),
            tick: Spring::new(0.0, 260.0, 1.0),
            ticks: None,
            broken: Spring::new(0.0, 300.0, 0.5),
            mood: Mood::None,
            loud: 0.0,
            silent: 9.0,
            flow: 0.0,
            quick: 1.0,
            since: 0.0,
            from: None,
            till: 0.0,
            level: Spring::new(0.0, 1500.0, 0.9),
            hiss: Spring::new(0.0, 900.0, 1.0),
            was: vec![(0.0, 0.0)],
            rest: 0.0,
            last: Heard::default(),
            lit: [1.0; N],
            bright: [1.0; N],
            pieces: vec![],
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

    pub fn colour(&mut self, h: Hue, now: bool) {
        for (tone, to) in self.tones.iter_mut().flatten().zip(h.tones().into_iter().flatten()) {
            if now {
                tone.jump(to);
            } else {
                tone.to = to;
            }
        }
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
        self.seen.jump(1.0);
        self.broken.to = 0.0;
        self.tick.to = 0.0;
        if fresh {
            self.seat.jump(1.0);
        }
        self.seat.to = 1.0;
    }

    /// Nobody talks any more. What was said is written down. Or it is written down once more, or
    /// there was nothing said.
    pub fn write(&mut self, h: Hue) {
        let fresh = !self.there();
        if self.doing == Doing::Listen {
            self.till = self.t;
        } else if fresh || self.mood != Mood::Fails {
            self.forget();
            (self.from, self.till) = (Some(self.t), self.t);
            self.w.to = H;
        }
        self.comes();
        if fresh {
            self.seat.jump(1.0);
        }
        self.seat.to = 1.0;
        self.h.to = H;
        self.seen.to = 1.0;
        self.broken.to = 0.0;
        self.mood = Mood::None;
        self.pieces.clear();
        self.spent = false;
        self.bare = None;
        self.colour(h, fresh);
        self.set(Doing::Write);
    }

    /// What was said.
    pub fn words(&mut self, all: &[Word], sheet: &mut dyn FnMut(&str) -> Glyphs) {
        self.pieces = all
            .iter()
            .map(|x| {
                let said = sheet(&x.said);
                let space = if x.tight { 0.0 } else { SPACE };
                Piece { said, typed: Some(said), same: true, space, w: Spring::new(said.w + space, 260.0, 1.0), turn: Spring::new(0.0, 520.0, 1.0) }
            })
            .collect();
        self.pulled = 0.0;
        self.set(Doing::Words);
    }

    /// They are put right.
    pub fn right(&mut self, all: &[Word], sheet: &mut dyn FnMut(&str) -> Glyphs) {
        for (p, x) in self.pieces.iter_mut().zip(all) {
            p.same = x.said == x.typed;
            p.typed = if p.same { Some(p.said) } else { (!x.typed.is_empty()).then(|| sheet(&x.typed)) };
            p.turn.to = 1.0;
        }
        self.set(Doing::Right);
    }

    pub fn go(&mut self) {
        self.spent = true;
        self.pulled = 0.0;
        self.bare = self.pieces.is_empty().then(|| (self.w.x - MID - 15.0 - R - GAP).max(0.0));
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

    fn text(&self) -> f32 {
        match self.pieces.last() {
            Some(last) => self.pieces.iter().map(|p| p.w.x).sum::<f32>() - last.space,
            None => self.bare.unwrap_or(0.0),
        }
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
            if self.from.is_none() && l > 0.05 {
                self.from = Some(self.t);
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
        for s in [&mut self.left, &mut self.x, &mut self.h, &mut self.born, &mut self.y, &mut self.seat, &mut self.broken, &mut self.seen] {
            s.step(dt);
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
            Doing::Words | Doing::Right => self.w.to = (PAD + long + GAP + R + MID).clamp(H, self.max),
            Doing::Done => self.w.to = H,
            _ => {}
        }
        if self.doing == Doing::Goes {
            let k = ((own - 0.07) / (LEAVES - 0.07)).clamp(0.0, 1.0);
            let all = long + GAP + R + 4.0;
            self.pulled = all * k * k * (1.6 - 0.6 * k);
            let left = (all - self.pulled).max(0.0);
            // The moon stands still, the text runs through it.
            let at = self.x.x + self.moon();
            self.w.jump(self.w.x.min((PAD * soft(left / 60.0) + left + MID).max(H)));
            self.x.jump(at - self.moon());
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
        let works = matches!(d, Doing::Write | Doing::Words | Doing::Right);
        if d != Doing::Note {
            self.apart += (if works { 1.0 } else { 0.0 } - self.apart) * ease(dt, 16.0);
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
        let all = (self.till - self.from.unwrap_or(self.till) + 0.05).max(0.4);
        let near = R + GAP;
        let span = (long - near).max(60.0);
        let k = if live { 0.0 } else { soft(if d == Doing::Write { own / if self.calm { 0.01 } else { 0.5 } } else { 1.0 }) };
        let rate = if live { PACE } else { mix(PACE.ln(), ((span - 6.0) / all).max(1.0).ln(), k).exp() };
        let text = self.text();
        // What was said, all of it between the two ends. It closes there, although somebody may
        // have stopped in the middle of a word.
        let whole = |dx: f32| {
            let past = dx - mix(from, near, k);
            let h = self.at(self.till - past / rate, 3.6 / rate * k);
            let closes = if d == Doing::Goes { 1.0 } else { self.apart };
            Heard { level: h.level * mix(1.0, soft(past / 30.0), closes), ..h }
        };
        let heard = |dx: f32| -> Heard {
            if live {
                return self.at(self.t - (dx - from).max(0.0) / rate, 0.0);
            }
            if d == Doing::Goes {
                let level = (0.3 + 0.12 * (dx * 0.06 + own * 26.0).sin()) * soft((near + text - self.pulled - dx) / 34.0);
                let was = if self.bare.is_some() { whole(dx + self.pulled) } else { Heard { level, hiss: 0.0 } };
                return Heard { level: mix(was.level, level, soft(own / 0.2)), hiss: 0.0 };
            }
            whole(dx)
        };
        // How bright each place is, 0 at the far end and 1 at the moon.
        let over = |at: f32, p: f32| hump(p - ((at / PASS).rem_euclid(1.0) * 1.5 - 0.2), 0.13);
        let lights = |p: f32| match d {
            Doing::Write => mix(1.0, 0.34 + 0.86 * over(own, p), soft(own / 0.25)),
            Doing::Words if own < 0.75 => 1.0 + 0.9 * hump(own - p * RUN - 0.3, 0.13),
            Doing::Words => mix(1.0, 0.6 + 0.55 * over(own - 0.75, p), soft((own - 0.75) / 0.25)),
            _ => 1.0,
        };
        let dim = 1.0 - self.seen.x.clamp(0.0, 1.0);
        let put = |dx: f32, along: f32, u: f32, v: f32, gone: f32, set: f32| {
            let h = heard(dx);
            Column {
                x: moon - dx,
                along,
                u,
                v,
                gone: 1.0 - (1.0 - gone) * (1.0 - dim) * soft(dx / 5.0),
                set,
                level: h.level,
                hiss: h.hiss,
                bright: lights(1.0 - (dx - near) / span),
                rest: 0.0,
            }
        };
        let sets = |dx: f32| match d {
            Doing::Listen | Doing::Write | Doing::Done => 0.0,
            Doing::Words if self.calm => soft(own / 0.25),
            Doing::Words => soft((own - (1.0 - (dx - near) / span) * RUN) / 0.26),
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
        // The voice itself, as far as there are no letters.
        let begins = if self.pieces.is_empty() { 0.0 } else { near + text };
        let voice = match d {
            Doing::Listen | Doing::Write => true,
            Doing::Note => self.pieces.is_empty(),
            Doing::Words => begins < long,
            _ => false,
        };
        if dim < 0.99 && !self.spent && voice {
            let n = ((long - begins) / 2.4).ceil().max(2.0);
            let begun = each.len();
            for i in 0..=n as usize {
                let dx = begins + (long - begins) * i as f32 / n;
                // What is longer than the words closes like them, and is gone.
                let set = sets(dx);
                each.push(put(dx, -dx, 0.0, 0.0, set, set));
            }
            ends(&each, begun);
        }
        if d == Doing::Goes && !self.calm {
            // Between the moon and the text it is a ribbon already.
            let to = (near - self.pulled).max(0.0);
            let last = if self.pieces.is_empty() { 0.0 } else { sets(to) };
            if let Some(long) = self.bare {
                let long = near + long - self.pulled;
                if long > 1.0 {
                    let begun = each.len();
                    let n = (long / 3.0).ceil().max(2.0);
                    for i in 0..=n as usize {
                        let dx = long * i as f32 / n;
                        each.push(put(dx, -dx - self.pulled, 0.0, 0.0, 0.0, 0.0));
                    }
                    ends(&each, begun);
                }
            } else if to > 1.0 {
                let begun = each.len();
                for i in 0..16 {
                    let dx = to * i as f32 / 15.0;
                    each.push(put(dx, -dx, 0.0, 0.0, 1.0 - soft(own / 0.1), last * soft((dx - 8.0) / (to - 8.0).max(1.0))));
                }
                ends(&each, begun);
            }
        }
        // The words, from the last to the first.
        if dim < 0.99 && d != Doing::Done {
            let mut dx = near - self.pulled;
            let fades = if d == Doing::Goes && self.calm { soft(own / 0.2) } else { 0.0 };
            for (i, p) in self.pieces.iter().enumerate().rev() {
                let wide = p.w.x - if i + 1 == self.pieces.len() { p.space } else { 0.0 };
                if dx < long + 40.0 && dx + wide > -10.0 && wide > 0.05 {
                    let turn = p.turn.x;
                    let both: [Option<(Glyphs, f32)>; 2] = match p.typed {
                        _ if p.same => [Some((p.said, 0.0)), None],
                        Some(typed) => [Some((p.said, turn)), Some((typed, 1.0 - turn))],
                        None => [Some((p.said, soft((turn - 0.5) / 0.48))), None],
                    };
                    // Where a word was left out, there is still room between the others. The threads
                    // run on through it, without letters.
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
                            let here = dx + wide - px;
                            let set = sets(here);
                            each.push(if empty {
                                put(here, -here - self.pulled, g.u0 - step * 3.0, g.v, fades, set)
                            } else {
                                let set = if p.typed.is_some() { set } else { set * (1.0 + turn.clamp(0.0, 1.0)) };
                                put(here, -here - self.pulled, g.u0 + step * px, g.v, gone.max(fades), set)
                            });
                        }
                        ends(&each, begun);
                    }
                }
                dx += wide;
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
        (out.lit, out.bright) = (self.lit, self.bright);
        out.dark = 0.13 * (1.0 - soft(self.tick.x * 3.0));
        out.tick = self.tick.x.clamp(0.0, 1.0);
        out.broken = self.broken.x;
        (out.ink, out.near, out.far) = (ink, a, b);
        out.loud = self.loud;
        out.fade = if early { [1.0, mix(dusk, 12.0, k), mix(14.0 + left, 14.0, k)] } else { [fuller, 66.0, 14.0] };
        out.deep = if live { 0.35 } else { mix(0.35, 0.1, k) };
        out.reach = long;
        out.apart = self.apart;
    }
}

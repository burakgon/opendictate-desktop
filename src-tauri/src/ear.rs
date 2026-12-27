//! How the user sounds, moment by moment: how loud, and how much of it hisses. For what is drawn
//! while they speak, never for what is written down.
//!
//! Microphones are anything from very quiet to very loud, and no room is silent. So this learns
//! what nobody speaking sounds like, and what this voice is like when it is loud. What it tells
//! is always between the two: 0 is silence, 1 is a loud vowel.

use std::{
    f32::consts::TAU,
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        Arc,
    },
};

/// Steps a second.
pub const PACE: usize = 125;
/// The last two seconds.
const KEPT: usize = 256;
/// Above this many Hz it hisses.
const HISS: f32 = 3200.0;
/// How loud a silent room is before anything is known about it, and a voice.
const ROOM: f32 = 0.0008;
const VOICE: f32 = 0.06;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Heard {
    /// 0 to 1
    pub level: f32,
    /// How much of it is hiss, 0 to 1.
    pub hiss: f32,
}

/// What was heard last. One writes, anybody may read.
pub struct Ear {
    steps: [AtomicU32; KEPT],
    count: AtomicU64,
    /// What was learnt about this microphone stays for the next time.
    room: AtomicU32,
    voice: AtomicU32,
}

impl Default for Ear {
    fn default() -> Self {
        Self {
            steps: [const { AtomicU32::new(0) }; KEPT],
            count: AtomicU64::new(0),
            room: AtomicU32::new(ROOM.to_bits()),
            voice: AtomicU32::new(VOICE.to_bits()),
        }
    }
}

impl Ear {
    fn push(&self, h: Heard) {
        let part = |x: f32| (x.clamp(0.0, 1.0) * 65535.0) as u32;
        let n = self.count.load(Ordering::Relaxed);
        self.steps[n as usize % KEPT].store(part(h.level) << 16 | part(h.hiss), Ordering::Relaxed);
        self.count.store(n + 1, Ordering::Release);
    }

    /// How many steps there have been.
    pub fn count(&self) -> u64 {
        self.count.load(Ordering::Acquire)
    }

    /// Step number `i`. Silence, if there is no such step (any more).
    pub fn step(&self, i: u64) -> Heard {
        let n = self.count();
        if i >= n || n - i > KEPT as u64 {
            return Heard::default();
        }
        let both = self.steps[i as usize % KEPT].load(Ordering::Relaxed);
        let part = |x: u32| (x & 0xffff) as f32 / 65535.0;
        Heard { level: part(both >> 16), hiss: part(both) }
    }

    /// The steps from number `from` on.
    pub fn since(&self, from: u64) -> (u64, Vec<Heard>) {
        let n = self.count();
        (n, (from.max(n.saturating_sub(KEPT as u64 / 2))..n).map(|i| self.step(i)).collect())
    }

    /// Nobody is heard any more. A drawing that still looks then sees silence.
    pub fn rest(&self) {
        for _ in 0..8 {
            self.push(Heard::default());
        }
    }
}

/// Listens to sound as it comes in, and tells an [`Ear`].
pub struct Hearing {
    ear: Arc<Ear>,
    /// Samples in a step.
    each: usize,
    n: usize,
    /// How much there was in this step, and how much of it hissed.
    all: f32,
    high: f32,
    /// A step is shorter than the slowest swing of a voice: three of them don't tremble.
    was: [(f32, f32); 3],
    /// The filter that lets only the hissing through.
    keeps: f32,
    x: f32,
    y: f32,
    room: f32,
    voice: f32,
    /// The loudest of the last moments.
    peak: f32,
    /// The most silent moment in each of the last quarters of a second.
    lows: [f32; 5],
    steps: usize,
}

impl Hearing {
    pub fn new(ear: Arc<Ear>, rate: u32) -> Self {
        let rate = rate.max(1000) as f32;
        let swing = rate / (TAU * HISS);
        let known = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
        Self {
            each: (rate as usize / PACE).max(1),
            n: 0,
            all: 0.0,
            high: 0.0,
            was: [(0.0, 0.0); 3],
            keeps: swing / (swing + 1.0),
            x: 0.0,
            y: 0.0,
            room: known(&ear.room),
            voice: known(&ear.voice),
            peak: 0.0,
            lows: [f32::INFINITY; 5],
            steps: 0,
            ear,
        }
    }

    pub fn push(&mut self, mono: &[f32]) {
        for &x in mono {
            self.y = self.keeps * (self.y + x - self.x);
            self.x = x;
            self.all += x * x;
            self.high += self.y * self.y;
            self.n += 1;
            if self.n == self.each {
                self.was.rotate_left(1);
                self.was[2] = (self.all / self.n as f32, self.high / self.n as f32);
                (self.n, self.all, self.high) = (0, 0.0, 0.0);
                let heard = self.weigh();
                self.ear.push(heard);
            }
        }
    }

    fn weigh(&mut self) -> Heard {
        let (all, high) = self.was.iter().fold((0.0, 0.0), |s, w| (s.0 + w.0, s.1 + w.1));
        let loud = (all / 3.0).sqrt();
        if !loud.is_finite() {
            self.was = [(0.0, 0.0); 3];
            (self.x, self.y) = (0.0, 0.0);
            return Heard::default();
        }
        // The room is what is left between two words. Nobody speaks for a whole second without a
        // break, so what never falls silent is the room as well.
        if self.steps % (PACE / 4) == 0 {
            self.lows.rotate_left(1);
            self.lows[4] = f32::INFINITY;
        }
        self.steps += 1;
        self.lows[4] = self.lows[4].min(loud);
        let low = self.lows.iter().fold(f32::INFINITY, |a, b| a.min(*b));
        let known = self.steps > PACE * 3 / 4;
        self.room += (low - self.room) * if low < self.room { 0.2 } else if known { 0.04 } else { 0.0 };
        self.room = self.room.clamp(0.0001, 0.012);
        // How loud the voice gets is only learnt while there is one.
        self.peak = loud.max(self.peak * 0.9935);
        if loud > self.room * 4.0 {
            self.voice += (self.peak - self.voice) * if self.peak > self.voice { 0.25 } else { 0.012 };
        }
        self.voice = self.voice.clamp((self.room * 9.0).max(0.006), 0.5);
        self.ear.room.store(self.room.to_bits(), Ordering::Relaxed);
        self.ear.voice.store(self.voice.to_bits(), Ordering::Relaxed);
        let over = (loud - self.room * 2.0).max(0.0) / (self.voice - self.room * 2.0);
        let part = if all > 0.0 { high / all } else { 0.0 };
        let hiss = ((part - 0.18) / 0.45).clamp(0.0, 1.0);
        Heard { level: (over * 1.05).powf(0.62).min(1.0), hiss: hiss * hiss * (3.0 - 2.0 * hiss) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn tone(hz: f32, loud: f32, secs: f32) -> Vec<f32> {
        (0..(secs * RATE as f32) as usize).map(|i| (i as f32 / RATE as f32 * hz * TAU).sin() * loud).collect()
    }
    /// Noise that is the same every time.
    fn noise(loud: f32, secs: f32) -> Vec<f32> {
        let mut x = 7u32;
        (0..(secs * RATE as f32) as usize)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x as f32 / u32::MAX as f32 * 2.0 - 1.0) * loud
            })
            .collect()
    }
    fn hears(ear: &Arc<Ear>, h: &mut Hearing, sound: &[f32]) -> Vec<Heard> {
        let from = ear.count();
        let mut out = vec![];
        // As it comes from a microphone, a few milliseconds at a time.
        for part in sound.chunks(480) {
            h.push(part);
            let n = from + out.len() as u64;
            out.extend((n..ear.count()).map(|i| ear.step(i)));
        }
        out
    }
    fn mean(h: &[Heard]) -> Heard {
        let n = h.len() as f32;
        Heard { level: h.iter().map(|h| h.level).sum::<f32>() / n, hiss: h.iter().map(|h| h.hiss).sum::<f32>() / n }
    }

    #[test]
    fn a_room_is_silent_and_a_voice_is_loud() {
        for gain in [0.15, 1.0, 6.0] {
            let ear = Arc::new(Ear::default());
            let mut h = Hearing::new(ear.clone(), RATE);
            // It takes a moment to know a room.
            assert_eq!(hears(&ear, &mut h, &noise(0.002 * gain, 1.6)).len(), PACE * 8 / 5, "steps a second");
            // And it is still known the next time.
            h = Hearing::new(ear.clone(), RATE);
            let room = hears(&ear, &mut h, &noise(0.002 * gain, 1.0));
            assert!(mean(&room).level < 0.05, "gain {gain}: {:?}", mean(&room));
            // A few words, with breaks between them. After the first ones it knows how loud they are.
            let mut last = vec![];
            for _ in 0..6 {
                last = hears(&ear, &mut h, &tone(180.0, 0.12 * gain, 0.3));
                let pause = hears(&ear, &mut h, &noise(0.002 * gain, 0.12));
                assert!(pause[8].level < 0.12, "gain {gain}: {pause:?}");
            }
            let loud = mean(&last[6..]);
            assert!(loud.level > 0.75, "gain {gain}: {loud:?}");
            assert!(loud.hiss < 0.05, "gain {gain}: {loud:?}");
        }
    }

    #[test]
    fn an_s_hisses() {
        let ear = Arc::new(Ear::default());
        let mut h = Hearing::new(ear.clone(), RATE);
        hears(&ear, &mut h, &tone(200.0, 0.1, 0.4));
        let s = mean(&hears(&ear, &mut h, &tone(6000.0, 0.02, 0.2))[4..]);
        assert!(s.hiss > 0.9 && (0.15..0.6).contains(&s.level), "{s:?}");
    }

    #[test]
    fn what_is_gone_is_silence() {
        let ear = Ear::default();
        assert_eq!(ear.step(0), Heard::default());
        for i in 0..300 {
            ear.push(Heard { level: (i % 10) as f32 / 10.0, hiss: 0.5 });
        }
        assert_eq!(ear.step(1), Heard::default());
        assert!((ear.step(299).level - 0.9).abs() < 0.001 && (ear.step(299).hiss - 0.5).abs() < 0.001);
        assert_eq!(ear.step(300), Heard::default());
        assert_eq!(ear.since(290).1.len(), 10);
        assert_eq!(ear.since(0), (300, (172..300).map(|i| ear.step(i)).collect()));
    }

    #[test]
    fn a_broken_microphone_breaks_nothing() {
        let ear = Arc::new(Ear::default());
        let mut h = Hearing::new(ear.clone(), RATE);
        h.push(&[f32::NAN; 1000]);
        let after = hears(&ear, &mut h, &tone(200.0, 0.1, 0.4));
        assert!(after.last().is_some_and(|h| h.level > 0.5), "{:?}", after.last());
    }
}

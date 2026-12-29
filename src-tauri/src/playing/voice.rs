//! What the user said, while something was playing.
//!
//! Most of what a video leaves in a dictation is explained by the way from the speakers to the microphone, and taken out like
//! the others in a call (see `meetings::echo`). But small speakers rattle, and a room goes on for longer than we look: what is
//! left is quiet, and a model still writes down every word it can make out. So this learns how much of what is played leaks
//! through at each pitch. Where there is clearly more than that, somebody speaks at the microphone, and where there isn't,
//! nothing is let through.
//!
//! Meetings don't use it. There everybody in the room counts, however quiet they are.

use std::ops::Range;

use realfft::num_complex::Complex32;

use super::During;
use crate::{
    audio::TARGET_RATE,
    meetings::echo::{explain, Delays, Explained, BINS, HOP},
};

/// The user's own words.
pub struct Voice {
    /// Silence, if they haven't said anything.
    pub samples: Vec<f32>,
    /// For how many seconds they spoke.
    pub spoken: f32,
}

/// Less than this, in seconds, and nobody has said anything.
pub const A_WORD: f32 = 0.15;

/// Where voices are: 200 Hz to 4 kHz.
const PITCHES: Range<usize> = 8..160;
/// What was played is heard for a while: so much of it is left 10 ms later.
const FADES: f32 = 0.82;
/// A voice is so many times louder than whatever may leak through, at so many of its pitches.
const CLEARLY: f32 = 4.0;
const MANY: f32 = 0.12;
/// So many frames of 10 ms before and after a word belong to it.
const BEFORE: usize = 15;
const AFTER: usize = 25;
/// What is heard may be what is played, or is it for sure, if they rise and fall together that well (at most 1).
const ALIKE: f32 = 0.45;
const THE_SAME: f32 = 0.7;
/// Over so many frames to each side, looked at every few frames.
const AROUND: usize = 16;
const EVERY: usize = 4;
/// So many frames of 10 ms after it was played, nothing is left of it in the room.
const ROOM: usize = 14;

const NOTHING: f32 = 1e-20;

/// At least so many samples of what was played can be heard: that is longer than OpenDictate's own chimes, which Linux and
/// Windows hear with everything else. They have no words, and nothing can be learned from them.
const LITTLE: usize = TARGET_RATE as usize / 2;
/// Where less than this part of it is left, no loudspeaker in a room was heard, but a cable.
const CABLE: f32 = 0.003;
/// Long recordings are cleaned in parts of so many samples, not to fill the memory. So many belong to two of them.
const PART: usize = TARGET_RATE as usize * 120;
const SHARED: usize = TARGET_RATE as usize * 2;

/// Takes what was played `during` a recording out of what the microphone heard, at 16 kHz and with so many `threads`.
/// `None` when there is nothing to take out: nothing was playing, or in headphones. Also when the microphone is what is
/// played, because somebody has connected them: then they want it written down.
pub fn own(mic: &[f32], during: &During, threads: usize) -> Option<Voice> {
    own_by(PART, mic, during, threads)
}

/// The same in parts of at most `long` samples.
pub fn own_by(long: usize, mic: &[f32], during: &During, threads: usize) -> Option<Voice> {
    let len = mic.len().min(during.samples.len());
    let (mic, played) = (&mic[..len], &during.samples[..len]);
    if played.iter().filter(|v| v.abs() > 1e-4).count() < LITTLE {
        return None;
    }
    let delays = Delays::find(mic, played, threads)?;
    log::debug!("it is heard {:.0} ms after it was played", delays.usual() * 1000.0);
    let pieces = delays.pieces(mic, played, threads);
    if !pieces.is_empty() {
        log::debug!("a little of the sound got lost, {} times", pieces.len() - 1);
    }
    // Whoever listens to their own microphone hears themselves a moment later. That is no echo, it is the voice. When the
    // microphone loses something, it only looks like that from then on: so what counts is the beginning.
    let begins = pieces.iter().find(|(piece, _)| piece.len() > TARGET_RATE as usize).map_or(&delays, |(_, delays)| delays);
    if begins.usual() < 0.0 {
        return None;
    }
    let parts = len.saturating_sub(SHARED).div_ceil(long - SHARED).max(1);
    let step = len.saturating_sub(SHARED) / parts;
    let mut all = Voice { samples: vec![0.0; len], spoken: 0.0 };
    let mut cable = true;
    for n in 0..parts {
        let part = n * step..if n + 1 == parts { len } else { (n + 1) * step + SHARED };
        let (voice, only_that) = part_of(mic, during, &delays, &pieces, part.clone(), threads);
        // From one to the next.
        let enters = |i: usize| if n == 0 { 1.0 } else { (i as f32 / SHARED as f32).min(1.0) };
        let leaves = |i: usize| if n + 1 == parts { 1.0 } else { ((part.len() - i) as f32 / SHARED as f32).min(1.0) };
        for (i, v) in voice.samples.iter().enumerate() {
            all.samples[part.start + i] += v * enters(i).min(leaves(i));
        }
        all.spoken += voice.spoken;
        cable &= only_that;
    }
    if cable {
        return None;
    }
    // What else would be left is no word.
    if all.spoken <= A_WORD {
        all.samples.fill(0.0);
    }
    Some(all)
}

/// The user's words in a part of a recording, and whether the microphone heard nothing but exactly what was played.
fn part_of(mic: &[f32], during: &During, delays: &Delays, pieces: &[(Range<usize>, Delays)], part: Range<usize>, threads: usize) -> (Voice, bool) {
    let Explained { spectra, count, heard, mut echo, mut played } = explain(mic, &during.samples, delays, part.clone(), threads);
    // Between two moments at which sound got lost, the way that belongs to them, wherever it explains more.
    for (piece, delays) in pieces.iter().filter(|(p, _)| p.start < part.end && p.end > part.start) {
        let first = piece.start.saturating_sub(part.start) / HOP;
        let other = explain(mic, &during.samples, delays, part.start + first * HOP..piece.end.min(part.end), threads);
        let left = |echo: &[Complex32]| loud(&heard[first * BINS..].iter().zip(echo).map(|(h, e)| h - e).collect::<Vec<_>>());
        let (before, now) = (left(&echo[first * BINS..]), left(&other.echo));
        for t in 0..now.len() {
            let near = |of: &[f32]| of[around(t, now.len())].iter().sum::<f32>();
            if near(&now) < near(&before) {
                let (from, to) = (t * BINS..(t + 1) * BINS, (first + t) * BINS..(first + t + 1) * BINS);
                echo[to.clone()].copy_from_slice(&other.echo[from.clone()]);
                played[to].copy_from_slice(&other.played[from]);
            }
        }
    }
    let mut rest: Vec<Complex32> = heard.iter().zip(&echo).map(|(h, e)| h - e).collect();
    let cable = {
        let (heard, rest) = (loud(&heard), loud(&rest));
        let audible = heard.iter().copied().fold(0.0, f32::max) * 1e-3;
        low(heard.iter().zip(rest).filter(|(h, _)| **h > audible).map(|(h, r)| r / h).collect(), 0.9) < CABLE
    };
    let left = even(&rest, count);
    let far = lasting(&played, count);
    let noise = room(&left, count);
    let like = likeness(&left, &far, &noise);
    let nobody = nobody(&rest, &echo, &like);
    let leaks = leaks(&left, &far, &noise, &echo, &nobody);
    let may = |t: usize, b: usize| leaks[b] * far[t * BINS + b];

    // Where somebody speaks, judged by a tenth of a second.
    let more: Vec<f32> = (0..count)
        .map(|t| PITCHES.filter(|b| left[t * BINS + b] > CLEARLY * (may(t, *b) + noise[*b])).count() as f32 / PITCHES.len() as f32)
        .collect();
    let mut speaks: Vec<bool> = (0..count).map(|t| around(t, count).map(|t| more[t]).sum::<f32>() / around(t, count).len() as f32 > MANY).collect();
    // Where nobody knows what was played, it was the user if they speak right before it, or go on afterwards.
    for missed in during.missed.iter().filter(|m| m.start < part.end && m.end > part.start) {
        let (start, end) = (missed.start.saturating_sub(part.start), missed.end - part.start);
        let over = ((end as f32 / TARGET_RATE as f32 + delays.usual().max(0.0)) * 100.0) as usize + ROOM;
        let (from, to) = ((start / HOP).saturating_sub(NEAR), over.min(count));
        let user = speaks[from.saturating_sub(BEFORE)..from].contains(&true) || speaks[to..(to + BEFORE).min(count)].contains(&true);
        speaks[from..to].iter_mut().for_each(|s| *s &= user);
    }
    let mut open = vec![false; count];
    for t in (0..count).filter(|t| speaks[*t]) {
        open[t.saturating_sub(BEFORE)..(t + AFTER).min(count)].fill(true);
    }
    // Speakers that rattle are clearly louder than what leaks through at other times. But they don't have words of their own.
    let spoken = (0..count).filter(|t| speaks[*t] && like[*t] < ALIKE).count() as f32 / 100.0;

    let mut gate = 0f32;
    let mut gains = vec![1f32; BINS];
    for (t, open) in open.into_iter().enumerate() {
        gate += (f32::from(open) - gate) * 0.35;
        for (b, gain) in gains.iter_mut().enumerate() {
            let i = t * BINS + b;
            let there = left[i].max(NOTHING);
            // The room itself is always heard: sudden silence is not what a model is used to.
            let floor = (noise[b] / there).min(1.0).sqrt();
            let voice = (1.0 - may(t, b) / there).max(0.0).sqrt();
            let wanted = (voice * gate).max(floor);
            // Quick to open, slower to close, so that words keep their ends.
            *gain = if wanted > *gain { *gain * 0.3 + wanted * 0.7 } else { *gain * 0.5 + wanted * 0.5 };
            rest[i] *= *gain;
        }
    }
    (Voice { samples: spectra.synthesise(&mut rest, part.len()), spoken }, cable)
}

/// A tenth of a second.
const NEAR: usize = 5;
fn around(t: usize, count: usize) -> Range<usize> {
    t.saturating_sub(NEAR)..(t + NEAR + 1).min(count)
}

/// The power of each frame where voices are.
fn loud(frames: &[Complex32]) -> Vec<f32> {
    frames.chunks_exact(BINS).map(|f| f[PITCHES].iter().map(|v| v.norm_sqr()).sum()).collect()
}

/// The power of each frame at each pitch, together with its neighbours.
fn even(frames: &[Complex32], count: usize) -> Vec<f32> {
    let raw: Vec<f32> = frames.iter().map(|v| v.norm_sqr()).collect();
    let mut out = vec![0f32; raw.len()];
    for t in 0..count {
        let times = t.saturating_sub(1)..(t + 2).min(count);
        for b in 0..BINS {
            let pitches = b.saturating_sub(1)..(b + 2).min(BINS);
            let sum: f32 = times.clone().map(|t| raw[t * BINS..][pitches.clone()].iter().sum::<f32>()).sum();
            out[t * BINS + b] = sum / (times.len() * pitches.len()) as f32;
        }
    }
    out
}

/// What was played, and the room that goes on after it.
fn lasting(played: &[Complex32], count: usize) -> Vec<f32> {
    let mut out = vec![0f32; played.len()];
    let mut tail = vec![0f32; BINS];
    for t in 0..count {
        let frame = &played[t * BINS..(t + 1) * BINS];
        for b in 0..BINS {
            let pitches = b.saturating_sub(1)..(b + 2).min(BINS);
            let now = frame[pitches.clone()].iter().map(|v| v.norm_sqr()).sum::<f32>() / pitches.len() as f32;
            tail[b] = (tail[b] * FADES).max(now);
            out[t * BINS + b] = tail[b];
        }
    }
    out
}

/// How loud the room is by itself, at each pitch: as in its quietest moments.
fn room(left: &[f32], count: usize) -> Vec<f32> {
    (0..BINS).map(|b| low((0..count).map(|t| left[t * BINS + b]).collect(), 0.1) * 1.6).collect()
}

/// The value that `part` of them are below.
fn low(mut of: Vec<f32>, part: f32) -> f32 {
    let at = (of.len() as f32 * part) as usize;
    if of.is_empty() { 0.0 } else { *of.select_nth_unstable_by(at, f32::total_cmp).1 }
}

/// The frames in which nobody but the speakers is heard.
fn nobody(rest: &[Complex32], echo: &[Complex32], like: &[f32]) -> Vec<bool> {
    let count = like.len();
    let (rest, echo) = (loud(rest), loud(echo));
    let near = |of: &[f32], t: usize| of[around(t, count)].iter().sum::<f32>();
    // Most of what is heard is explained by what is played, or it is alike beyond doubt.
    (0..count).map(|t| like[t] >= THE_SAME || like[t] >= ALIKE && near(&rest, t) < near(&echo, t) * 0.7).collect()
}

/// How much of what is played may leak through at each pitch.
fn leaks(left: &[f32], far: &[f32], noise: &[f32], echo: &[Complex32], nobody: &[bool]) -> Vec<f32> {
    let count = nobody.len();
    // Half a second is enough to learn it from.
    let learns = nobody.iter().filter(|n| **n).count() >= 50;
    let each: Vec<f32> = (0..BINS)
        .map(|b| {
            let at = |t: usize| t * BINS + b;
            let loudest = (0..count).map(|t| far[at(t)]).fold(0.0, f32::max);
            let part = |t: usize| (left[at(t)] - noise[b]).max(0.0) / far[at(t)];
            let parts: Vec<f32> = (0..count).filter(|t| (nobody[*t] || !learns) && far[at(*t)] > loudest * 1e-3).map(part).collect();
            if learns {
                return low(parts, 0.5) * 4.0;
            }
            // Somebody who hardly stops leaves too little to learn from. But at each pitch they do stop now and then, and what
            // leaks through is only a small part of what is explained.
            let explained = (0..count).map(|t| echo[at(t)].norm_sqr()).sum::<f32>() / (0..count).map(|t| far[at(t)]).sum::<f32>().max(NOTHING);
            low(parts, 0.2).min(explained * 0.2) * 6.0
        })
        .collect();
    // Pitches next to each other leak alike.
    (0..BINS).map(|b| low(each[b.saturating_sub(3)..(b + 4).min(BINS)].to_vec(), 0.5)).collect()
}

/// How well what is heard rises and falls with what was played, for every frame: 1 is the same, 0 has nothing to do with it.
/// However speakers bend a sound, it keeps its rhythm. Somebody in the room has their own.
fn likeness(left: &[f32], far: &[f32], noise: &[f32]) -> Vec<f32> {
    const BANDS: usize = 24;
    let bands: Vec<Range<usize>> = (0..BANDS)
        .map(|i| {
            let edge = |i: usize| (8.0 * 25f32.powf(i as f32 / BANDS as f32)) as usize;
            edge(i)..edge(i + 1).max(edge(i) + 1)
        })
        .collect();
    let mean = |of: &[f32]| of.iter().sum::<f32>() / of.len() as f32;
    let loud = |of: &[f32]| -> Vec<[f32; BANDS]> { of.chunks_exact(BINS).map(|f| std::array::from_fn(|k| mean(&f[bands[k].clone()]))).collect() };
    // As the ear hears it, over a floor.
    let ears = |of: Vec<[f32; BANDS]>, floor: &[f32; BANDS]| -> Vec<[f32; BANDS]> { of.iter().map(|f| std::array::from_fn(|k| (f[k] + floor[k]).ln())).collect() };
    let was_played = loud(far);
    let quiet: [f32; BANDS] = std::array::from_fn(|k| was_played.iter().map(|f| f[k]).fold(0.0, f32::max) * 1e-4 + 1e-12);
    let rooms: [f32; BANDS] = std::array::from_fn(|k| mean(&noise[bands[k].clone()]) * 0.5 + 1e-12);
    let (heard, was_played) = (ears(loud(left), &rooms), ears(was_played, &quiet));

    let count = heard.len();
    // Around `t`, if one of them is `late`.
    let together = |t: usize, late: isize| {
        let times = t.saturating_sub(AROUND)..(t + AROUND + 1).min(count);
        let before = |t: usize| &was_played[(t as isize - late).clamp(0, count as isize - 1) as usize];
        // Each band against its own mean: the colour of the room and of the speakers doesn't matter.
        let (mut mh, mut mp) = ([0f32; BANDS], [0f32; BANDS]);
        for t in times.clone() {
            for k in 0..BANDS {
                mh[k] += heard[t][k] / times.len() as f32;
                mp[k] += before(t)[k] / times.len() as f32;
            }
        }
        let (mut both, mut hh, mut pp) = (0f32, 0f32, 0f32);
        for t in times {
            for k in 0..BANDS {
                let (a, b) = (heard[t][k] - mh[k], before(t)[k] - mp[k]);
                both += a * b;
                hh += a * a;
                pp += b * b;
            }
        }
        both / (hh * pp).sqrt().max(1e-6)
    };
    let mut out = vec![0f32; count];
    for t in (0..count).step_by(EVERY) {
        let best = [-2, 0, 2, 4].into_iter().map(|late| together(t, late)).fold(0.0, f32::max);
        for t in t..(t + EVERY).min(count) {
            // Where hardly anything is played, nothing can be like it.
            let plays = (0..BANDS).filter(|k| was_played[t][*k] > (quiet[*k] * 30.0).ln()).count() > 4;
            out[t] = if plays { best } else { 0.0 };
        }
    }
    out
}

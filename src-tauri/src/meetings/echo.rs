//! Takes the other side of a call out of the microphone track.
//!
//! Without headphones the microphone also hears the speakers, and the others' words would be
//! written down twice - the second time as the user's. We know what the speakers played and have
//! all the time in the world, so this is easier than in a live call: for every few seconds, find
//! the path from speaker to microphone that explains the recording best, subtract what came along
//! it, and turn down what is left of it.

use std::sync::Arc;

use realfft::{num_complex::Complex32, ComplexToReal, RealFftPlanner, RealToComplex};

use super::speech::{samples, RATE};

const FRAME: usize = 640; // 40 ms
const HOP: usize = 160; // 10 ms
const BINS: usize = FRAME / 2 + 1;
/// Length of the path in frames: the first reflections of a room.
const TAPS: usize = 10;
/// Frames the path is estimated over, and how far apart these estimates are.
const BLOCK: usize = 500;
const STEP: usize = 250;
/// How far the tracks may be apart: buffers in the sound cards, and the way through the air.
/// One of them may also have begun later than it seems.
const EARLIEST: f32 = -0.65;
const LATEST: f32 = 0.9;

struct Spectra {
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
    window: Vec<f32>,
}

impl Spectra {
    fn new() -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        // The square root of a Hann window, for analysis and synthesis: together they add up to 1.
        let window = (0..FRAME).map(|i| (std::f32::consts::PI * i as f32 / FRAME as f32).sin()).collect();
        Self { forward: planner.plan_fft_forward(FRAME), inverse: planner.plan_fft_inverse(FRAME), window }
    }

    fn frames(len: usize) -> usize {
        len.div_ceil(HOP) + FRAME / HOP - 1
    }

    /// All frames of `audio`, one after the other. Frame `t` begins at sample `(t - 3) * HOP`.
    fn analyse(&self, audio: impl Fn(isize) -> f32, len: usize) -> Vec<Complex32> {
        let count = Self::frames(len);
        let mut out = vec![Complex32::default(); count * BINS];
        let mut time = vec![0f32; FRAME];
        for t in 0..count {
            let begin = (t * HOP) as isize - (FRAME - HOP) as isize;
            for (i, v) in time.iter_mut().enumerate() {
                *v = audio(begin + i as isize) * self.window[i];
            }
            self.forward.process(&mut time, &mut out[t * BINS..(t + 1) * BINS]).expect("sizes match");
        }
        out
    }

    fn synthesise(&self, frames: &mut [Complex32], len: usize) -> Vec<f32> {
        let mut out = vec![0f32; len];
        let mut time = vec![0f32; FRAME];
        // The windows overlap four times, which adds up to 2; the transform scales by FRAME.
        let scale = 1.0 / (2.0 * FRAME as f32);
        for (t, frame) in frames.chunks_exact_mut(BINS).enumerate() {
            frame[0].im = 0.0;
            frame[BINS - 1].im = 0.0;
            self.inverse.process(frame, &mut time).expect("sizes match");
            let begin = (t * HOP) as isize - (FRAME - HOP) as isize;
            for (i, v) in time.iter().enumerate() {
                if let Some(o) = usize::try_from(begin + i as isize).ok().and_then(|p| out.get_mut(p)) {
                    *o += v * self.window[i] * scale;
                }
            }
        }
        out
    }
}

fn power(audio: &[f32]) -> f32 {
    audio.iter().map(|v| v * v).sum::<f32>() / audio.len().max(1) as f32
}

/// Quieter than this and nobody can be heard.
const SILENCE: f32 = 1e-7; // -70 dBFS

/// How many samples later the microphone hears what the speakers play, where it can be told.
fn delay(mic: &[f32], system: &[f32]) -> Option<isize> {
    let (earliest, latest) = ((EARLIEST * RATE as f32) as isize, (LATEST * RATE as f32) as isize);
    let size = (mic.len() + latest as usize).next_power_of_two();
    let mut planner = RealFftPlanner::<f32>::new();
    let (forward, inverse) = (planner.plan_fft_forward(size), planner.plan_fft_inverse(size));
    let spectrum = |audio: &[f32]| {
        let mut time = audio.to_vec();
        time.resize(size, 0.0);
        let mut out = forward.make_output_vec();
        forward.process(&mut time, &mut out).expect("sizes match");
        out
    };
    let (m, s) = (spectrum(mic), spectrum(system));
    // Only the phase counts, and only where there is speech.
    let (low, high) = (200 * size / RATE, 3800 * size / RATE);
    let mut cross: Vec<Complex32> = m
        .iter()
        .zip(&s)
        .enumerate()
        .map(|(i, (m, s))| {
            let c = m * s.conj();
            if (low..high).contains(&i) && c.norm_sqr() > 0.0 { c / c.norm().powf(0.85) } else { Complex32::default() }
        })
        .collect();
    let mut lags = inverse.make_output_vec();
    inverse.process(&mut cross, &mut lags).expect("sizes match");
    let at = |lag: isize| lags[lag.rem_euclid(size as isize) as usize];
    let best = (earliest..=latest).max_by(|a, b| at(*a).total_cmp(&at(*b)))?;
    let spread = ((earliest..=latest).map(|l| at(l) * at(l)).sum::<f32>() / (latest - earliest) as f32).sqrt();
    (at(best) > spread * 9.0).then_some(best)
}

/// The filter from `x` (speakers, `TAPS` frames back) to `y` (microphone) for one frequency.
/// Frames in which the user speaks say little about it, so they count less, the louder they are.
fn path(x: &dyn Fn(usize, usize) -> Complex32, y: &dyn Fn(usize) -> Complex32, frames: std::ops::Range<usize>) -> Option<[Complex32; TAPS]> {
    let mut h = [Complex32::default(); TAPS];
    let mean = frames.clone().map(|t| y(t).norm_sqr()).sum::<f32>() / frames.len() as f32;
    if mean <= 0.0 {
        return None;
    }
    let mut before = [Complex32::default(); TAPS];
    for round in 0..3 {
        let mut r = [[Complex32::default(); TAPS]; TAPS];
        let mut p = [Complex32::default(); TAPS];
        for t in frames.clone() {
            for (l, b) in before.iter_mut().enumerate() {
                *b = x(t, l);
            }
            let target = y(t);
            let weight = if round == 0 {
                1.0 / mean
            } else {
                let predicted: Complex32 = h.iter().zip(&before).map(|(h, x)| h * x).sum();
                1.0 / ((target - predicted).norm_sqr() + mean * 0.01)
            };
            for i in 0..TAPS {
                let scaled = before[i].conj() * weight;
                p[i] += scaled * target;
                for j in i..TAPS {
                    r[i][j] += scaled * before[j];
                }
            }
        }
        let trace: f32 = (0..TAPS).map(|i| r[i][i].re).sum();
        if trace <= 0.0 {
            return None;
        }
        for (i, row) in r.iter_mut().enumerate() {
            row[i].re += trace / TAPS as f32 * 1e-3;
        }
        h = solve(r, p)?;
    }
    Some(h)
}

/// Solves R h = p for a Hermitian R, of which only the upper half is filled in.
#[allow(clippy::needless_range_loop)] // two rows of the same matrix at a time
fn solve(mut r: [[Complex32; TAPS]; TAPS], mut p: [Complex32; TAPS]) -> Option<[Complex32; TAPS]> {
    // R = U^H U
    for i in 0..TAPS {
        for k in 0..i {
            let u = r[k][i];
            for j in i..TAPS {
                let v = u.conj() * r[k][j];
                r[i][j] -= v;
            }
        }
        let pivot = r[i][i].re;
        if pivot.is_nan() || pivot <= 0.0 {
            return None;
        }
        let root = pivot.sqrt();
        for v in &mut r[i][i..] {
            *v /= root;
        }
    }
    for i in 0..TAPS {
        for k in 0..i {
            let v = r[k][i].conj() * p[k];
            p[i] -= v;
        }
        p[i] /= r[i][i].re;
    }
    for i in (0..TAPS).rev() {
        for k in i + 1..TAPS {
            let v = r[i][k] * p[k];
            p[i] -= v;
        }
        p[i] /= r[i][i].re;
    }
    Some(p)
}

/// The microphone track without what came out of the speakers, and how many seconds later it was
/// heard there. Both tracks cover the same time. `None` when there is nothing to remove: the user
/// wears headphones.
pub fn cancel(mic: &[f32], system: &[f32]) -> Option<(Vec<f32>, f32)> {
    let len = mic.len().min(system.len());
    let (mic, system) = (&mic[..len], &system[..len]);
    if len < samples(1.0) || power(system) < SILENCE || power(mic) < SILENCE {
        return None;
    }
    // The delay, wherever a piece of the recording shows one clearly.
    let window = samples(8.0);
    let mut delays: Vec<(usize, isize)> = (0..len)
        .step_by(window / 2)
        .filter_map(|begin| {
            let end = (begin + window).min(len);
            let (m, s) = (&mic[begin..end], &system[begin..end]);
            if end - begin < samples(1.0) || power(m) < SILENCE || power(s) < SILENCE {
                return None;
            }
            delay(m, s).map(|d| ((begin + end) / 2, d))
        })
        .collect();
    if delays.is_empty() {
        return None;
    }
    // One odd value between equal neighbours is a mistake.
    let near = |a: isize, b: isize| (a - b).abs() < samples(0.02) as isize;
    let mut sorted: Vec<isize> = delays.iter().map(|(_, d)| *d).collect();
    sorted.sort_unstable();
    let usual = sorted[sorted.len() / 2];
    let agree: Vec<bool> = (0..delays.len())
        .map(|i| near(delays[i].1, usual) || (i > 0 && near(delays[i].1, delays[i - 1].1)) || delays.get(i + 1).is_some_and(|n| near(delays[i].1, n.1)))
        .collect();
    let mut keep = agree.iter();
    delays.retain(|_| *keep.next().unwrap_or(&false));
    if delays.is_empty() {
        delays.push((0, usual));
    }
    let delay_at = |sample: usize| delays.iter().min_by_key(|(at, _)| at.abs_diff(sample)).map_or(usual, |(_, d)| *d);

    let spectra = Spectra::new();
    let count = Spectra::frames(len);
    let y = spectra.analyse(|i| usize::try_from(i).ok().and_then(|i| mic.get(i)).copied().unwrap_or(0.0), len);
    // What the microphone should have heard, block by block, blended from one to the next.
    let mut echo = vec![Complex32::default(); count * BINS];
    let mut begin = 0;
    let mut shifted: Option<(isize, Vec<Complex32>)> = None;
    while begin < count {
        let end = (begin + BLOCK).min(count);
        // The last block reaches back so that it is as long as the others.
        let from = end.saturating_sub(BLOCK);
        let middle = (from + (end - from) / 2) * HOP;
        // A little earlier than measured: the strongest path need not be the first one.
        let shift = delay_at(middle) - 2 * HOP as isize;
        if shifted.as_ref().is_none_or(|(s, _)| *s != shift) {
            let x = spectra.analyse(|i| usize::try_from(i - shift).ok().and_then(|i| system.get(i)).copied().unwrap_or(0.0), len);
            shifted = Some((shift, x));
        }
        let Some((_, x)) = &shifted else { break };
        let far: f32 = x[from * BINS..end * BINS].iter().map(|v| v.norm_sqr()).sum();
        if far / ((end - from) * FRAME * FRAME) as f32 > SILENCE {
            for bin in 1..BINS {
                let past = |t: usize, l: usize| if t >= l { x[(t - l) * BINS + bin] } else { Complex32::default() };
                let near = |t: usize| y[t * BINS + bin];
                let Some(h) = path(&past, &near, from..end) else { continue };
                for t in begin..end {
                    let predicted: Complex32 = (0..TAPS).map(|l| h[l] * past(t, l)).sum();
                    // Fades in over the first half of the block and out over the second.
                    let position = t - begin;
                    let fade_in = if begin == 0 { 1.0 } else { (position as f32 / STEP as f32).min(1.0) };
                    let fade_out = if end == count || position < STEP { 1.0 } else { 1.0 - (position - STEP) as f32 / STEP as f32 };
                    echo[t * BINS + bin] += predicted * fade_in.min(fade_out);
                }
            }
        }
        if end == count {
            break;
        }
        begin += STEP;
    }

    subtract(&y, &echo, count).map(|mut out| (spectra.synthesise(&mut out, len), usual as f32 / RATE as f32))
}

/// Subtracts the echo and turns down what the subtraction leaves of it.
fn subtract(y: &[Complex32], echo: &[Complex32], count: usize) -> Option<Vec<Complex32>> {
    let voice = 8..BINS * 4 / 8; // 200 Hz to 4 kHz
    let band = |s: &[Complex32], t: usize| s[t * BINS..(t + 1) * BINS][voice.clone()].iter().map(|v| v.norm_sqr()).sum::<f32>();
    let mut rest: Vec<Complex32> = y.iter().zip(echo).map(|(y, e)| y - e).collect();
    let (heard, predicted, left): (Vec<f32>, Vec<f32>, Vec<f32>) = {
        let each = |s: &[Complex32]| (0..count).map(|t| band(s, t)).collect();
        (each(y), each(echo), each(&rest))
    };
    // With headphones the prediction explains nothing: leave everything alone.
    let total: f32 = heard.iter().sum();
    let loud: Vec<usize> = (0..count).filter(|t| predicted[*t] > total / count as f32 * 0.02).collect();
    let explained = 1.0 - loud.iter().map(|t| left[*t]).sum::<f32>() / loud.iter().map(|t| heard[*t]).sum::<f32>().max(f32::MIN_POSITIVE);
    if loud.is_empty() || explained < 0.12 && predicted.iter().sum::<f32>() < total * 0.12 {
        return None;
    }
    let mut tail = vec![0f32; BINS];
    let mut gains = vec![1f32; BINS];
    for t in 0..count {
        // Is anyone speaking in the room, over the echo? Judged over a tenth of a second.
        let around = t.saturating_sub(5)..(t + 6).min(count);
        let (e, l) = around.fold((0.0, 0.0), |(e, l), i| (e + predicted[i], l + left[i]));
        let only_echo = if e > 0.0 { (1.0 - (l / e - 0.25) / 0.35).clamp(0.0, 1.0) } else { 0.0 };
        for bin in 0..BINS {
            let i = t * BINS + bin;
            // The echo's reverberation goes on after the path we look at has ended.
            tail[bin] = (tail[bin] * 0.82).max(echo[i].norm_sqr());
            let after = rest[i].norm_sqr();
            let expected = tail[bin] * (0.18 + 0.6 * only_echo);
            let gain = ((after - expected) / after.max(f32::MIN_POSITIVE)).clamp(0.0, 1.0).sqrt();
            let gain = gain.max(0.06) * (1.0 - 0.9 * only_echo);
            // Quick to open, slower to close, so that words keep their ends.
            gains[bin] = if gain > gains[bin] { gains[bin] * 0.3 + gain * 0.7 } else { gains[bin] * 0.6 + gain * 0.4 };
            rest[i] *= gains[bin];
        }
    }
    Some(rest)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::meetings::speech::{
        self,
        tests::{hiss, voice},
    };

    /// Plays `audio` in a small room: a cheap speaker, a delay, and walls.
    pub fn room(audio: &[f32], level: f32, delay: f32) -> Vec<f32> {
        let noise = hiss(0.35, 1.0);
        let path: Vec<f32> = noise
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let t = i as f32 / RATE as f32;
                let direct = if i == 0 { 1.0 } else { 0.0 };
                direct + if i % 7 == 0 { n * 0.35 * (-t * 6.9 / 0.35).exp() } else { 0.0 }
            })
            .collect();
        let (mut last, mut slow) = (0.0, 0.0);
        let speaker: Vec<f32> = audio
            .iter()
            .map(|v| {
                let driven = (v * 2.0).tanh() / 2.0;
                slow = 0.93 * (slow + driven - last); // hardly any bass
                last = driven;
                slow
            })
            .collect();
        let late = (delay * RATE as f32) as usize;
        let taps: Vec<(usize, f32)> = path.iter().copied().enumerate().filter(|(_, p)| *p != 0.0).collect();
        (0..audio.len())
            .map(|i| taps.iter().take_while(|(k, _)| k + late <= i).map(|(k, p)| speaker[i - late - k] * p).sum::<f32>() * level)
            .collect()
    }

    fn mix(parts: &[&[f32]]) -> Vec<f32> {
        (0..parts[0].len()).map(|i| parts.iter().map(|p| p[i]).sum()).collect()
    }

    fn db(a: f32, b: f32) -> f32 {
        10.0 * (a / b.max(1e-12)).log10()
    }

    fn silence(secs: f32) -> Vec<f32> {
        vec![0.0; samples(secs)]
    }

    #[test]
    fn windows_add_up() {
        let audio = voice(1.3, 0.3, 150.0);
        let spectra = Spectra::new();
        let mut frames = spectra.analyse(|i| usize::try_from(i).ok().and_then(|i| audio.get(i)).copied().unwrap_or(0.0), audio.len());
        let back = spectra.synthesise(&mut frames, audio.len());
        assert!(audio.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1e-4));
    }

    #[test]
    fn finds_the_delay() {
        let mut far = hiss(6.0, 0.2);
        far.iter_mut().enumerate().for_each(|(i, v)| *v *= (i as f32 / 3000.0).sin().abs());
        for delay_secs in [0.02, 0.35, 0.85] {
            let mic = mix(&[&room(&far, 0.4, delay_secs), &hiss(6.0, 0.001)]);
            let found = delay(&mic, &far).unwrap();
            assert!((found - samples(delay_secs) as isize).abs() < 20, "{found}");
        }
        // The computer's track began half a second too late.
        let mic = mix(&[&room(&far, 0.4, 0.05), &hiss(6.0, 0.001)]);
        let late = [silence(0.6), far[..samples(5.4)].to_vec()].concat();
        assert!((delay(&mic, &late).unwrap() + samples(0.55) as isize).abs() < 20);
        assert_eq!(delay(&voice(6.0, 0.2, 130.0), &hiss(6.0, 0.2)), None);
    }

    #[test]
    fn removes_the_others_and_keeps_the_user() {
        // The others speak for 5 s, then the user, then both.
        let far = [voice(5.0, 0.3, 210.0), silence(3.0), voice(4.0, 0.3, 190.0)].concat();
        let far: Vec<f32> = far.iter().zip(hiss(12.0, 0.05)).map(|(v, n)| v + n * v.abs().min(0.2) * 3.0).collect();
        let user = [silence(5.0), voice(7.0, 0.2, 110.0)].concat();
        let echo = room(&far, 0.5, 0.06);
        let mic = mix(&[&user, &echo, &hiss(12.0, 0.0008)]);
        let (clean, delay) = cancel(&mic, &far).unwrap();
        assert!(clean.len() == mic.len() && (delay - 0.06).abs() < 0.005, "{delay}");
        let part = |a: &[f32], from: f32, to: f32| power(&a[samples(from)..samples(to)]);
        let removed = db(part(&mic, 1.0, 4.5), part(&clean, 1.0, 4.5));
        assert!(removed > 22.0, "echo only: {removed} dB");
        let kept = db(part(&clean, 5.5, 7.5), part(&user, 5.5, 7.5));
        assert!(kept.abs() < 1.0, "user only: {kept} dB");
        let both = db(part(&clean, 8.5, 11.5), part(&user, 8.5, 11.5));
        assert!(both.abs() < 3.0, "both: {both} dB");
    }

    #[test]
    fn leftovers_are_not_speech() {
        let far = [voice(6.0, 0.3, 210.0), silence(4.0), voice(6.0, 0.3, 190.0)].concat();
        let far: Vec<f32> = far.iter().zip(hiss(16.0, 0.05)).map(|(v, n)| v + n * v.abs().min(0.2) * 3.0).collect();
        // The user speaks once in between, and says a word while the others speak.
        let user = [silence(7.0), voice(2.0, 0.2, 110.0), silence(4.0), voice(0.8, 0.2, 110.0), silence(2.2)].concat();
        let mic = mix(&[&user, &room(&far, 0.6, 0.06), &hiss(16.0, 0.0008)]);
        let (clean, _) = cancel(&mic, &far).unwrap();
        let found: Vec<(f32, f32)> = speech::find_in_rest(&clean, &mic).iter().map(|r| (speech::secs(r.start), speech::secs(r.end))).collect();
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].0 > 6.5 && found[0].1 < 9.7, "{found:?}");
        assert!(found[1].0 > 12.4 && found[1].1 < 14.6, "{found:?}");
    }

    #[test]
    fn leaves_headphones_alone() {
        let far = voice(6.0, 0.3, 210.0);
        let mic = mix(&[&voice(6.0, 0.2, 117.0), &hiss(6.0, 0.001)]);
        assert!(cancel(&mic, &far).is_none());
        assert!(cancel(&mic, &silence(6.0)).is_none());
        assert!(cancel(&[], &[]).is_none());
    }
}

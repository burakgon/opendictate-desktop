//! Finding speech in a recording: which parts are worth transcribing, and where it can be cut
//! without cutting someone off.

use std::ops::Range;

use crate::audio::TARGET_RATE;

pub const RATE: usize = TARGET_RATE as usize;
/// 20 ms.
const FRAME: usize = RATE / 50;

pub fn samples(secs: f32) -> usize {
    (secs * RATE as f32) as usize
}

pub fn secs(samples: usize) -> f32 {
    samples as f32 / RATE as f32
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|v| v * v).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

/// Loudness of every 20 ms, without the rumble below the voice (air conditioning, desk bumps).
fn loudness(samples: &[f32]) -> Vec<f32> {
    let (mut x0, mut y0) = (0f32, 0f32);
    let high_passed: Vec<f32> = samples
        .iter()
        .map(|&x| {
            y0 = 0.955 * (y0 + x - x0);
            x0 = x;
            y0
        })
        .collect();
    high_passed.chunks(FRAME).map(rms).collect()
}

fn percentile(values: impl Iterator<Item = f32>, p: f32) -> f32 {
    let mut v: Vec<f32> = values.collect();
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * p) as usize]
}

/// The stretches with speech in them. Rather one too many than a quiet voice lost: this only has
/// to spare the model long silences, which cost time and make some of them invent words.
pub fn find(samples: &[f32]) -> Vec<Range<usize>> {
    find_where(samples, |_, _| true)
}

/// The same in a recording that an echo was taken out of. Where next to nothing remained of what
/// the microphone heard, that is a leftover and not somebody speaking.
pub fn find_in_rest(rest: &[f32], heard: &[f32]) -> Vec<Range<usize>> {
    let before = loudness(heard);
    let mut found = find_where(rest, |i, loud| before.get(i).is_none_or(|b| loud > b * 0.25));
    found.retain(|r| heard.get(r.clone()).is_none_or(|h| rms(&rest[r.clone()]) > rms(h) * 0.15));
    found
}

fn find_where(samples: &[f32], counts: impl Fn(usize, f32) -> bool) -> Vec<Range<usize>> {
    let loud = loudness(samples);
    // Stretches of pure zeros (nothing playing, a muted microphone) say nothing about the room.
    let floor = percentile(loud.iter().copied().filter(|v| *v > 1e-5), 0.10);
    let threshold = (floor * 2.5).clamp(0.0012, 0.02);
    let (merge, before, after) = (50, 13, 18); // frames: 1 s, 260 ms, 360 ms
    let mut found: Vec<(usize, usize, usize)> = Vec::new(); // first frame, last frame, loud frames
    for (i, _) in loud.iter().enumerate().filter(|(i, v)| **v > threshold && counts(*i, **v)) {
        match found.last_mut() {
            Some((_, last, count)) if i - *last <= merge => (*last, *count) = (i, *count + 1),
            _ => found.push((i, i, 1)),
        }
    }
    let mut out: Vec<Range<usize>> = Vec::new();
    // Clicks and single knocks are shorter than any word.
    for (first, last, _) in found.into_iter().filter(|(_, _, count)| *count >= 6) {
        let range = first.saturating_sub(before) * FRAME..((last + 1 + after) * FRAME).min(samples.len());
        match out.last_mut() {
            Some(previous) if range.start <= previous.end => previous.end = range.end,
            _ => out.push(range),
        }
    }
    out
}

/// Where somebody speaks about as loud as in `known`, but outside of it. Shorter than two seconds
/// it may just as well be a cough or a chair.
pub fn find_beyond(samples: &[f32], known: &[Range<f32>]) -> Vec<Range<usize>> {
    let loud = loudness(samples);
    let inside = |i: usize| known.iter().any(|k| within(i, k));
    let quiet = quietest(&loud, known);
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut voiced: Vec<usize> = Vec::new();
    for i in 0..=loud.len() {
        if i < loud.len() && !inside(i) {
            if loud[i] > quiet {
                voiced.push(i);
            }
            continue;
        }
        if let (true, Some(first), Some(last)) = (voiced.len() >= 100, voiced.first(), voiced.last()) {
            out.push(first.saturating_sub(13) * FRAME..((last + 1 + 18) * FRAME).min(samples.len()));
        }
        voiced.clear();
    }
    out
}

/// For how many seconds of each of these somebody really speaks.
pub fn spoken(samples: &[f32], known: &[Range<f32>]) -> Vec<f32> {
    let loud = loudness(samples);
    let quiet = quietest(&loud, known);
    known.iter().map(|k| secs((0..loud.len()).filter(|i| within(*i, k) && loud[*i] > quiet).count() * FRAME)).collect()
}

/// The middle of a frame lies within `k`.
fn within(i: usize, k: &Range<f32>) -> bool {
    k.contains(&secs(i * FRAME + FRAME / 2))
}

/// What is quieter than this isn't one of the voices in `known`.
fn quietest(loud: &[f32], known: &[Range<f32>]) -> f32 {
    let spoken = loud.iter().enumerate().filter(|(i, _)| known.iter().any(|k| within(*i, k)));
    (percentile(spoken.map(|(_, v)| *v), 0.7) * 0.3).max(0.0012)
}

/// The best place to cut within `tracks` (which cover the same time): the middle of the longest
/// stretch in which nobody speaks on any of them.
pub fn cut(tracks: &[&[f32]]) -> usize {
    let per_track: Vec<Vec<f32>> = tracks.iter().map(|t| loudness(t)).collect();
    let frames = per_track.iter().map(Vec::len).min().unwrap_or(0);
    if frames == 0 {
        return 0;
    }
    let loud: Vec<f32> = (0..frames).map(|i| per_track.iter().map(|t| t[i]).fold(0.0, f32::max)).collect();
    const SILENT: f32 = 0.0012;
    let quiet = (percentile(loud.iter().copied(), 0.15) * 1.8).max(SILENT);
    let (mut best, mut start) = (0..0, None);
    for i in 0..=frames {
        if loud.get(i).is_some_and(|l| *l <= quiet) {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            if i - s > best.len() {
                best = s..i;
            }
        }
    }
    // Somebody who speaks without a break is about equally loud throughout. Then it is the
    // quietest third of a second.
    let frame = if best.is_empty() || best.len() > frames / 2 && quiet > SILENT {
        let around = |i: usize| {
            let near = &loud[i.saturating_sub(8)..(i + 9).min(frames)];
            near.iter().sum::<f32>() / near.len() as f32
        };
        (0..frames).min_by(|a, b| around(*a).total_cmp(&around(*b))).unwrap_or(0)
    } else {
        (best.start + best.end) / 2
    };
    frame * FRAME
}

/// Audio put together from several places, remembering where each part came from.
#[derive(Default)]
pub struct Clip {
    pub samples: Vec<f32>,
    parts: Vec<Part>,
    pauses: usize,
}

struct Part {
    at: usize,
    from: usize,
    len: usize,
    /// How many pauses there were before it.
    pauses: usize,
}

/// Silence between the parts, and what a longer pause adds to it.
const GAP: f32 = 0.5;
const PAUSE: f32 = 1.0;

impl Clip {
    /// Adds a part of the recording that starts at sample `from`, brought to an even loudness:
    /// people sit at different distances from the microphone.
    pub fn add(&mut self, audio: &[f32], from: usize) {
        if !self.samples.is_empty() {
            self.samples.resize(self.samples.len() + samples(GAP), 0.0);
        }
        self.parts.push(Part { at: self.samples.len(), from, len: audio.len(), pauses: self.pauses });
        let frames: Vec<f32> = audio.chunks(FRAME).map(rms).collect();
        let voice = percentile(frames.iter().copied(), 0.8);
        let peak = audio.iter().fold(0f32, |m, v| m.max(v.abs()));
        let gain = if voice > 0.0 { (0.08 / voice).clamp(0.5, 10.0).min(0.95 / peak.max(1e-6)) } else { 1.0 };
        self.samples.extend(audio.iter().map(|v| v * gain));
    }

    /// What comes next has nothing to do with what came before.
    pub fn pause(&mut self) {
        if !self.samples.is_empty() {
            self.samples.resize(self.samples.len() + samples(PAUSE), 0.0);
            self.pauses += 1;
        }
    }

    pub fn secs(&self) -> f32 {
        secs(self.samples.len())
    }

    /// Where a time in this clip (in seconds) is in the recording. Times in between two parts
    /// belong to the nearer one.
    pub fn original(&self, at: f32) -> f32 {
        let at = samples(at.max(0.0));
        match self.parts.iter().min_by_key(|p| p.distance(at)) {
            Some(p) => secs(p.from + at.saturating_sub(p.at).min(p.len)),
            None => 0.0,
        }
    }

    /// Where a stretch of this clip is in the recording. Many models have a word last until the next
    /// one begins, which may be in another part: only what is covered for longer counts. And nobody
    /// goes on with a sentence after a pause.
    pub fn stretch(&self, start: f32, end: f32) -> (f32, f32) {
        let Some(most) = self.part(start, end) else { return (0.0, 0.0) };
        let (start, end) = (samples(start.max(0.0)), samples(end.max(0.0)));
        let covers = |i: &usize| {
            let p = &self.parts[*i];
            p.pauses == self.parts[most].pauses && end.min(p.at + p.len).saturating_sub(start.max(p.at)) > samples(0.3)
        };
        let first = (0..most).find(covers).unwrap_or(most);
        let last = (most + 1..self.parts.len()).rev().find(covers).unwrap_or(most);
        let within = |i: usize, at: usize| secs(self.parts[i].from + at.saturating_sub(self.parts[i].at).min(self.parts[i].len));
        (within(first, start), within(last, end))
    }

    /// The part a stretch of the clip overlaps most, or else the nearest one, as its index. Models
    /// are only roughly right about when a word begins, and some words take no time at all.
    pub fn part(&self, start: f32, end: f32) -> Option<usize> {
        let (start, end) = (samples(start.max(0.0)), samples(end.max(0.0)));
        let overlap = |p: &Part| end.min(p.at + p.len).saturating_sub(start.max(p.at));
        let most = (0..self.parts.len()).filter(|i| overlap(&self.parts[*i]) > 0).max_by_key(|i| overlap(&self.parts[*i]));
        most.or_else(|| (0..self.parts.len()).min_by_key(|i| self.parts[*i].distance(start.midpoint(end))))
    }
}

impl Part {
    fn distance(&self, at: usize) -> usize {
        if at < self.at { self.at - at } else { at.saturating_sub(self.at + self.len) }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Something voice-like: a buzz with syllables.
    pub fn voice(secs: f32, level: f32, pitch: f32) -> Vec<f32> {
        (0..samples(secs))
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let syllable = (t * 4.0 * std::f32::consts::PI).sin().abs();
                let buzz: f32 = (1..12).map(|h| (t * pitch * h as f32 * std::f32::consts::TAU).sin() / h as f32).sum();
                buzz * syllable * level * 0.5
            })
            .collect()
    }

    pub fn hiss(secs: f32, level: f32) -> Vec<f32> {
        let mut seed = 7u32;
        (0..samples(secs))
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed as f32 / u32::MAX as f32 - 0.5) * 2.0 * level
            })
            .collect()
    }

    #[test]
    fn finds_speech_between_silences() {
        let mut a = hiss(3.0, 0.001);
        a.extend(voice(2.0, 0.2, 140.0));
        a.extend(hiss(4.0, 0.001));
        a.extend(voice(1.0, 0.01, 200.0)); // someone far away
        a.extend(hiss(3.0, 0.001));
        let found = find(&a);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(secs(found[0].start) > 2.5 && secs(found[0].end) < 5.6);
        assert!(secs(found[1].start) > 8.5 && secs(found[1].end) < 10.6);
        assert!(find(&hiss(5.0, 0.0005)).is_empty());
        assert!(find(&vec![0.0; RATE]).is_empty());
        assert!(find(&[]).is_empty());
    }

    #[test]
    fn keeps_speech_without_pauses() {
        let a = voice(20.0, 0.2, 120.0);
        assert_eq!(find(&a).iter().map(|r| r.len()).sum::<usize>(), a.len());
    }

    #[test]
    fn cuts_where_nobody_speaks() {
        let mut a = voice(3.0, 0.2, 140.0);
        a.extend(hiss(2.0, 0.0005));
        a.extend(voice(3.0, 0.2, 140.0));
        // The other side talks during the first half of that pause.
        let mut b = hiss(3.0, 0.0005);
        b.extend(voice(1.0, 0.2, 200.0));
        b.extend(hiss(4.0, 0.0005));
        let at = secs(cut(&[&a, &b]));
        assert!((4.2..4.9).contains(&at), "{at}");
        assert_eq!(cut(&[]), 0);
    }

    #[test]
    fn clips_remember_where_parts_came_from() {
        let mut clip = Clip::default();
        clip.add(&vec![0.1; samples(2.0)], samples(10.0));
        clip.add(&vec![0.1; samples(3.0)], samples(60.0));
        assert_eq!(clip.secs(), 5.5);
        assert_eq!(clip.original(1.0), 11.0);
        assert_eq!(clip.original(2.1), 12.0);
        assert_eq!(clip.original(2.4), 60.0);
        assert_eq!(clip.original(3.5), 61.0);
        assert_eq!(clip.original(99.0), 63.0);
        assert_eq!(clip.part(1.5, 2.2), Some(0));
        assert_eq!(clip.part(2.0, 4.0), Some(1));
        // Neither of them, but nearer to one, and a word that takes no time.
        assert_eq!((clip.part(2.1, 2.3), clip.part(2.3, 2.4), clip.part(3.0, 3.0)), (Some(0), Some(1), Some(1)));
        // A word that lasts until the next one begins, one that begins too early, and a sentence.
        assert_eq!((clip.stretch(1.5, 2.6), clip.stretch(2.4, 3.0), clip.stretch(1.0, 4.0)), ((11.5, 12.0), (60.0, 60.5), (11.0, 61.5)));
        // What comes after a pause is further away.
        clip.pause();
        clip.add(&vec![0.1; samples(1.0)], samples(90.0));
        assert_eq!((clip.secs(), clip.original(7.0)), (8.0, 90.0));
        // It has nothing to do with what came before, also when the model thinks so.
        assert_eq!((clip.stretch(5.0, 8.0), clip.stretch(1.0, 7.5)), ((90.0, 91.0), (11.0, 63.0)));
    }

    #[test]
    fn finds_what_was_passed_over() {
        let mut a = voice(4.0, 0.2, 140.0);
        a.extend(hiss(1.0, 0.001));
        a.extend(voice(3.0, 0.2, 140.0));
        a.extend(hiss(1.0, 0.03)); // a cough, or a chair
        a.extend(voice(4.0, 0.2, 140.0));
        assert!(find_beyond(&a, &[0.0..4.2, 4.8..13.0]).is_empty());
        let found = find_beyond(&a, &[0.0..4.2, 9.0..13.0]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((4.5..5.1).contains(&secs(found[0].start)) && (8.0..9.0).contains(&secs(found[0].end)), "{found:?}");
        // Nobody else is worth listening to where next to nothing is said.
        assert!(find_beyond(&a, &[0.0..4.2, 4.8..12.5]).is_empty());
        assert!(find_beyond(&hiss(5.0, 0.0005), &[]).is_empty());
    }

    #[test]
    fn evens_out_loudness() {
        let mut clip = Clip::default();
        clip.add(&voice(2.0, 0.02, 140.0), 0);
        clip.add(&voice(2.0, 0.4, 140.0), 0);
        let (quiet, loud) = (rms(&clip.samples[..samples(2.0)]), rms(&clip.samples[samples(2.5)..]));
        assert!(loud / quiet < 1.6, "{quiet} {loud}");
        assert!(clip.samples.iter().all(|v| v.abs() <= 1.0));
    }
}

//! The words appear while somebody is still speaking. They are only for the eyes: what is typed is written down at the end,
//! from the whole recording, because nobody understands half a sentence as well as a whole one.
//!
//! A model on this computer reads along whenever there is one, whoever writes the final text: nothing is sent anywhere, and
//! nothing is paid for. Without one, the model on the web is only asked if the user wants that, a phrase at a time.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    audio::{self, Captured, TARGET_RATE},
    engine::{is_hallucination, Engine},
    local,
    playing::{self, During},
    providers::{self, Endpoint, SttRequest},
    settings::Settings,
    words,
};

/// How often it looks for something new.
const LOOK: Duration = Duration::from_millis(120);
/// So much has to be new, in seconds, before what was said is written down once more.
const NEW: f32 = 0.35;
/// A phrase is at least that long, and at most.
const SHORT: f32 = 1.2;
const LONG: f32 = 16.0;
/// Seconds of silence that end one.
const PAUSE: f32 = 0.45;
/// So many seconds before what is new help to tell it from what is only being played.
const BEFORE: f32 = 4.0;
/// Whoever needs longer for a phrase can't keep up with somebody who speaks.
const SLOW: Duration = Duration::from_millis(2600);

pub enum Reader {
    /// A model on this computer.
    Here(String),
    /// The one that writes the final text.
    Online(Box<Endpoint>, String),
}

impl Reader {
    /// Who reads along, if anybody does.
    pub fn of(settings: &Settings) -> Option<Self> {
        let d = &settings.dictation;
        if !d.live {
            return None;
        }
        let own = (d.stt.provider == local::PROVIDER).then_some(d.stt.model.as_str());
        if let Some(model) = local::quickest(own, settings.language(false)) {
            return Some(Self::Here(model));
        }
        if !d.live_online || own.is_some() {
            return None;
        }
        Some(Self::Online(Box::new(Endpoint::resolve(&settings.providers, &d.stt.provider).ok()?), d.stt.model.clone()))
    }

    async fn read(&self, engine: &Engine, pcm: Vec<f32>, language: Option<&str>, terms: &[String]) -> anyhow::Result<String> {
        match self {
            Self::Here(model) => local::glance(model, &pcm, language, terms).await,
            Self::Online(ep, model) => providers::transcribe(engine.http(), ep, SttRequest { model, wav: audio::encode_wav(&pcm, TARGET_RATE)?, language, terms }).await,
        }
    }
}

/// Reads along for as long as `goes_on`, and tells every time what has been understood so far. Whoever drops it ends it at
/// once, also what the model is just doing: the final text doesn't wait for it.
pub async fn read_along(engine: Arc<Engine>, reader: Reader, settings: Settings, goes_on: impl Fn() -> bool, tell: impl Fn(Vec<String>)) {
    let (language, terms) = (settings.language(false).map(String::from), settings.terms());
    if let Reader::Here(model) = &reader {
        local::warm_up(model).await;
    }
    // What is settled, and where in the recording the rest begins.
    let mut done: Vec<String> = vec![];
    let mut from = 0;
    // How much of the rest was there the last time.
    let mut known = 0;
    let mut slow = 0;
    let mut rate = 0.0;
    while goes_on() {
        tokio::time::sleep(LOOK).await;
        let before = from.min((BEFORE * rate) as usize);
        let Some(raw) = engine.recorder().since(from - before) else { continue };
        rate = raw.sample_rate as f32;
        let length = raw.samples.len().saturating_sub(before);
        if ((length - known.min(length)) as f32) < NEW * rate {
            continue;
        }
        known = length;
        let here = engine.clone();
        let Ok((pcm, part)) = tokio::task::spawn_blocking(move || prepare(&raw, before, |len| here.played(&raw, len))).await else { return };
        let (piece, settled) = match part {
            Part::Nothing => {
                // The last moment may be the beginning of a word.
                from += length - length.min(rate as usize / 2);
                known = 0;
                continue;
            }
            Part::Phrase(end) => (pcm[..end].to_vec(), Some(end)),
            // A phrase at a time is what is paid for.
            Part::Open if matches!(reader, Reader::Online(..)) => continue,
            Part::Open => (pcm, None),
        };
        let secs = piece.len() as f32 / TARGET_RATE as f32;
        let started = Instant::now();
        let text = match reader.read(&engine, piece, language.as_deref(), &terms).await {
            Ok(text) => text,
            Err(e) => {
                // The final text tells what is wrong, if it is something the user can do anything about.
                log::info!("nobody reads along any more: {e:#}");
                return;
            }
        };
        slow = if started.elapsed() > SLOW { slow + 1 } else { 0 };
        if slow > 1 {
            log::info!("the model is too slow to read along: {} ms for {secs:.1} s", started.elapsed().as_millis());
            return;
        }
        let text = if is_hallucination(&text, secs) { String::new() } else { text };
        let mut all = done.clone();
        all.extend(words::apart(&text));
        if let Some(end) = settled {
            from += (end as f32 * rate / TARGET_RATE as f32) as usize;
            known = 0;
            done.clone_from(&all);
        }
        if goes_on() && !all.is_empty() {
            tell(all);
        }
        // Half of the time the computer belongs to others.
        tokio::time::sleep(started.elapsed().min(SLOW)).await;
    }
}

#[derive(Debug, PartialEq)]
enum Part {
    /// Nobody has said anything.
    Nothing,
    /// Up to here it is over.
    Phrase(usize),
    /// Somebody is in the middle of it.
    Open,
}

/// `before`: so many of the samples aren't new. `played`: what was playing at the same time.
fn prepare(raw: &Captured, before: usize, played: impl Fn(usize) -> Option<During>) -> (Vec<f32>, Part) {
    let mut pcm = audio::resample_to_16k(&raw.samples, raw.sample_rate);
    if let Some(own) = played(pcm.len()).and_then(|played| playing::own(&pcm, &played, playing::threads())) {
        pcm = own.samples;
    }
    let old = (before as f32 * TARGET_RATE as f32 / raw.sample_rate.max(1) as f32) as usize;
    pcm.drain(..old.min(pcm.len()));
    let part = look(&pcm);
    (pcm, part)
}

/// Finds the last pause in what was said.
fn look(pcm: &[f32]) -> Part {
    const FRAME: usize = TARGET_RATE as usize / 50;
    let secs = |s: f32| (s * 50.0) as usize;
    let a = audio::analyse(pcm);
    if !a.has_speech {
        return if pcm.len() > secs(1.0) * FRAME { Part::Nothing } else { Part::Open };
    }
    let rms: Vec<f32> = pcm.chunks(FRAME).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let mut sorted = rms.clone();
    sorted.sort_by(f32::total_cmp);
    // Where somebody hardly stops, even the quietest moments belong to a word.
    let quiet = (sorted[sorted.len() / 7] * 3.0).min(sorted[sorted.len() * 9 / 10] * 0.3).max(0.0025);
    let mut found = None;
    let mut run = 0;
    for (i, v) in rms.iter().enumerate().skip(a.start / FRAME + secs(SHORT)) {
        run = if *v <= quiet { run + 1 } else { 0 };
        if run >= secs(PAUSE) {
            // In the middle of the silence, so that both sides have some of it.
            found = Some(i + 1 - run / 2);
        }
    }
    if found.is_none() && rms.len() > secs(LONG) {
        // Nobody breathes in: where it is quietest in the last third.
        let third = rms.len() * 2 / 3;
        let around = |i: usize| rms[i.saturating_sub(4)..(i + 5).min(rms.len())].iter().sum::<f32>();
        found = (third..rms.len() - 5).min_by(|a, b| around(*a).total_cmp(&around(*b)));
    }
    found.map_or(Part::Open, |i| Part::Phrase((i * FRAME).min(pcm.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(parts: &[(f32, bool)]) -> Vec<f32> {
        let mut out = vec![];
        for (secs, loud) in parts {
            let from = out.len();
            out.extend((0..(secs * 16_000.0) as usize).map(|i| {
                // Four syllables a second.
                let t = (from + i) as f32;
                (t * 0.2).sin() * if *loud { 0.2 * (t * std::f32::consts::TAU / 8000.0).sin().abs() } else { 0.0005 }
            }));
        }
        out
    }

    #[test]
    fn cuts_where_nobody_speaks() {
        assert_eq!(look(&sound(&[(0.5, false)])), Part::Open);
        assert_eq!(look(&sound(&[(3.0, false)])), Part::Nothing);
        assert_eq!(look(&sound(&[(0.3, false), (2.0, true)])), Part::Open);
        let Part::Phrase(at) = look(&sound(&[(0.3, false), (2.0, true), (0.8, false), (1.0, true)])) else { panic!("there is a pause") };
        assert!((2.4..3.0).contains(&(at as f32 / 16_000.0)), "{at}");
        // After a word or two it waits for more.
        assert_eq!(look(&sound(&[(0.3, false), (0.3, true), (0.6, false), (0.2, true)])), Part::Open);
        // Somebody never stops.
        let Part::Phrase(at) = look(&sound(&[(0.3, false), (18.0, true)])) else { panic!("it is too long") };
        assert!(at > 11 * 16_000);
    }
}

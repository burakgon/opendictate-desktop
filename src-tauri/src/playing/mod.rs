//! Music and videos that play while somebody dictates.
//!
//! The microphone hears them as well, and a model writes down their words with the user's. So OpenDictate listens to what the
//! computer plays for as long as somebody dictates, and takes that out of the recording. Everything plays on, and nobody has to
//! do anything. Whoever would rather have silence has the computer muted while they speak.
//!
//! Meetings know nothing of all this: there the others are to be heard, in the room and in the call.

mod mute;
mod voice;

use std::{
    ops::Range,
    sync::{
        mpsc::{self, RecvTimeoutError},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use parking_lot::Mutex;

use crate::{
    audio::{Resampler, TARGET_RATE},
    meetings::capture::{self, Ears},
    settings::Playing,
};

#[cfg_attr(not(target_os = "macos"), allow(unused_imports))]
pub use mute::{unmute_after_a_crash, Before};
pub use voice::{own, A_WORD};

/// How often what was played is collected, and how often somebody looks whether anything plays, or whether a call has begun.
const COLLECT: Duration = Duration::from_millis(30);
const LOOK: Duration = Duration::from_millis(if cfg!(target_os = "linux") { 1500 } else { 400 });
/// Nobody waits longer than this for a computer that doesn't want to be heard again.
const PATIENCE: Duration = Duration::from_secs(1);

/// What was played, and when.
#[derive(Default)]
pub struct Played {
    runs: Vec<Run>,
    /// Something was playing when somebody began to listen, and before that nobody did: since the first of these times, or from
    /// the beginning.
    missed: Vec<(Option<Instant>, Instant)>,
}

/// What was played during a recording, at 16 kHz and for as long as it.
pub struct During {
    pub samples: Vec<f32>,
    /// There something else may have been played.
    pub missed: Vec<Range<usize>>,
}

/// Sound without a break. On Windows nothing arrives while nothing plays, and speakers can be changed.
struct Run {
    /// Sound may arrive late, but never early: the earliest it can have begun is right.
    began: Instant,
    /// At 16 kHz.
    samples: Vec<f32>,
    resampler: Resampler,
}

/// Later than this, and there was a break.
const BREAK: f64 = 0.1;
/// Whoever begins to listen hears something after at most so many seconds, and what is played arrives after at most so many.
const STARTS: f64 = 0.5;
const ARRIVES: f64 = 0.2;

/// How many seconds after `b` `a` is. It can be before it.
fn after(a: Instant, b: Instant) -> f64 {
    a.saturating_duration_since(b).as_secs_f64() - b.saturating_duration_since(a).as_secs_f64()
}

fn secs(samples: usize) -> f64 {
    samples as f64 / f64::from(TARGET_RATE)
}

impl Played {
    /// The last of `raw` was `heard` then.
    fn arrive(&mut self, raw: &[f32], rate: u32, heard: Instant) {
        let long = raw.len() as f64 / f64::from(rate.max(1));
        let goes_on = |r: &&mut Run| r.resampler.rate() == rate && after(heard, r.began) - secs(r.samples.len()) - long < BREAK;
        let run = match self.runs.last_mut().filter(goes_on) {
            Some(run) => run,
            None => {
                self.runs.push(Run { began: heard, samples: vec![], resampler: Resampler::new(rate) });
                self.runs.last_mut().expect("it was just added")
            }
        };
        run.resampler.push(raw, &mut run.samples);
        let begins = heard.checked_sub(Duration::from_secs_f64(secs(run.samples.len()))).unwrap_or(heard);
        run.began = run.began.min(begins);
    }

    /// Whether there was anything at all.
    pub fn any(&self) -> bool {
        !self.runs.is_empty()
    }

    /// What was played from `began` on, for `len` samples. `None` if nothing was.
    pub fn since(&self, began: Instant, len: usize) -> Option<During> {
        let mut out = vec![0f32; len];
        let sample = |at: Instant| (after(at, began) * f64::from(TARGET_RATE)).round() as i64;
        for run in &self.runs {
            let at = sample(run.began);
            let (skip, at) = ((-at).max(0) as usize, at.max(0) as usize);
            for (o, s) in out.iter_mut().skip(at).zip(run.samples.iter().skip(skip)) {
                *o = *s;
            }
        }
        let place = |at: Instant| sample(at).clamp(0, len as i64) as usize;
        let before = self.missed.iter().map(|(from, until)| {
            let heard = self.runs.iter().map(|r| r.began).find(|b| (0.0..STARTS).contains(&after(*b, *until)));
            from.map_or(0, place)..place(heard.unwrap_or(*until))
        });
        let mut missed: Vec<_> = before.collect();
        if let Some(run) = self.runs.last() {
            let ended = place(run.began + Duration::from_secs_f64(secs(run.samples.len())));
            // The rest is still on its way, unless nothing plays any more.
            if secs(len - ended) < ARRIVES {
                missed.push(ended..len);
            }
        }
        missed.retain(|m| !m.is_empty());
        out.iter().any(|v| *v != 0.0).then_some(During { samples: out, missed })
    }
}

/// What is done about music and videos during one dictation.
pub struct Meanwhile {
    /// Dropping it ends that.
    goes_on: mpsc::Sender<()>,
    /// Tells when it has ended.
    ended: mpsc::Receiver<()>,
    played: Arc<Mutex<Played>>,
    /// The computer may be silent, and has to be heard again before anything else happens.
    mutes: bool,
}

impl Meanwhile {
    /// Begins `later`, without keeping anybody waiting. The computer is never muted while `others` have to be heard.
    pub fn begin(what: Playing, later: Duration, others: impl Fn() -> bool + Send + 'static) -> Option<Self> {
        let mutes = match what {
            Playing::Heard => return None,
            Playing::Muted => true,
            Playing::LeftOut | Playing::Paused => false,
        };
        let (goes_on, over) = mpsc::channel();
        let (ends, ended) = mpsc::channel();
        let played = Arc::new(Mutex::new(Played::default()));
        let into = played.clone();
        let thread = thread::Builder::new().name("od-playing".into()).spawn(move || {
            // Dropped last, when the computer can be heard again.
            let _ends = ends;
            accompany(mutes, later, &others, &into, &over);
        });
        thread.inspect_err(|e| log::warn!("nothing is done about what plays: {e}")).ok()?;
        Some(Self { goes_on, ended, played, mutes })
    }

    /// What has been played so far.
    pub fn played(&self) -> Arc<Mutex<Played>> {
        self.played.clone()
    }

    /// The dictation is over.
    pub fn end(self) -> Arc<Mutex<Played>> {
        let Self { goes_on, ended, played, mutes } = self;
        drop(goes_on);
        if mutes {
            let _ = ended.recv_timeout(PATIENCE);
        }
        played
    }
}

fn accompany(mutes: bool, later: Duration, others: &dyn Fn() -> bool, into: &Mutex<Played>, over: &mpsc::Receiver<()>) {
    let begun = Instant::now();
    if over.recv_timeout(later) != Err(RecvTimeoutError::Timeout) {
        return;
    }
    let mut silence: Option<mute::Silence> = None;
    let mut ears: Option<Ears> = None;
    let mut late = Duration::MAX;
    let mut collect = |ears: &Option<Ears>| {
        if let Some((raw, rate, heard)) = ears.as_ref().and_then(Ears::take) {
            into.lock().arrive(&raw, rate, heard);
            late = late.min(heard.elapsed());
        }
        late
    };
    let mut looked = None::<Instant>;
    // Until then it is known what was played.
    let mut known = None::<Instant>;
    loop {
        if looked.is_none_or(|l| l.elapsed() >= LOOK) {
            let now = Instant::now();
            looked = Some(now);
            // Somebody has put their headphones on, for example.
            ears = ears.filter(|e| !e.stale());
            // A call has begun meanwhile.
            silence = silence.filter(|_| !others());
            if silence.is_some() || ears.is_some() || !something_plays() {
                known = Some(now);
            } else {
                if mutes && !others() {
                    silence = mute::Silence::begin();
                }
                // Where it can't be muted, at least it isn't written down.
                if silence.is_none() && hearing() == "granted" {
                    ears = Ears::open(begun.elapsed().as_secs_f64()).inspect_err(|e| log::warn!("what is played can't be heard: {e:#}")).ok();
                    if ears.is_some() {
                        into.lock().missed.push((known, Instant::now()));
                    }
                }
            }
        }
        if over.recv_timeout(if ears.is_some() { COLLECT } else { LOOK }) != Err(RecvTimeoutError::Timeout) {
            let late = collect(&ears);
            if ears.is_some() && late < Duration::MAX {
                log::debug!("what was played came {} ms later", late.as_millis());
            }
            return;
        }
        collect(&ears);
    }
}

/// How many threads take out what was played. Somebody is waiting for their text, and has other things open.
pub fn threads() -> usize {
    thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 6))
}

/// Whether OpenDictate can hear what the computer plays: `granted`, `denied`, `undetermined` or `unsupported`.
pub fn hearing() -> &'static str {
    if capture::replaying(capture::Track::System) {
        return "granted";
    }
    #[cfg(target_os = "macos")]
    return crate::macos::system_audio::permission();
    #[cfg(target_os = "linux")]
    return if capture::can_monitor() { "granted" } else { "unsupported" };
    #[cfg(target_os = "windows")]
    return "granted";
}

/// Whether anything is being played at all.
fn something_plays() -> bool {
    if capture::replaying(capture::Track::System) {
        return true;
    }
    #[cfg(target_os = "macos")]
    return crate::macos::system_audio::something_plays();
    #[cfg(target_os = "linux")]
    {
        let list = crate::outside::command("pactl").args(["list", "sink-inputs"]).env("LC_ALL", "C").output();
        list.is_ok_and(|o| plays(&String::from_utf8_lossy(&o.stdout)))
    }
    #[cfg(target_os = "windows")]
    return mute::system::something_plays();
}

/// Whether one of the streams in a list of `pactl` is being heard. Our own chimes don't count.
#[cfg(any(target_os = "linux", test))]
fn plays(list: &str) -> bool {
    let line = |stream: &str, line: &str| stream.lines().any(|l| l.trim() == line);
    list.split("\n\n").any(|s| line(s, "Corked: no") && !s.to_lowercase().contains("application.process.binary = \"opendictate\""))
}

/// Something plays that OpenDictate could keep out of the text, if only the user allowed it. Only macOS wants to be asked.
#[cfg(target_os = "macos")]
pub fn could_help() -> bool {
    use crate::macos::system_audio;
    hearing() == "undetermined" && system_audio::something_plays() && system_audio::aloud()
}

#[cfg(test)]
impl Played {
    /// All of it, without a break.
    pub fn all(samples: Vec<f32>, began: Instant) -> Self {
        Self { runs: vec![Run { began, samples, resampler: Resampler::new(TARGET_RATE) }], missed: vec![] }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::meetings::{
        echo::tests::room,
        speech::tests::{hiss, voice},
    };

    const RATE: usize = TARGET_RATE as usize;

    fn power(a: &[f32]) -> f32 {
        a.iter().map(|v| v * v).sum::<f32>() / a.len() as f32
    }

    /// Somebody who says a few words now and then.
    pub fn video(secs: f32) -> Vec<f32> {
        let mut out = vec![];
        while out.len() < (secs * RATE as f32) as usize {
            out.extend(voice(2.6, 0.3, 210.0));
            out.extend(vec![0.0; RATE / 2]);
        }
        out.truncate((secs * RATE as f32) as usize);
        let grain = hiss(secs, 0.05);
        out.iter().zip(grain).map(|(v, n)| v + n * v.abs().min(0.2) * 3.0).collect()
    }

    pub fn mix(parts: &[&[f32]]) -> Vec<f32> {
        (0..parts[0].len()).map(|i| parts.iter().map(|p| p[i]).sum()).collect()
    }

    /// Somebody has listened to all of it.
    fn all(samples: Vec<f32>) -> During {
        During { samples, missed: vec![] }
    }

    #[test]
    fn only_the_user_is_left() {
        let secs = 9.0;
        let played = video(secs);
        let mut user = vec![0f32; RATE * 9];
        user[RATE * 4..RATE * 7].copy_from_slice(&voice(3.0, 0.2, 110.0));
        let mic = mix(&[&room(&played, 0.5, 0.04), &user, &hiss(secs, 0.0008)]);
        let own = own(&mic, &all(played), 2).unwrap();
        assert_eq!(own.samples.len(), mic.len());
        assert!(own.spoken > 1.5, "{} s", own.spoken);
        let part = |a: &[f32], from: usize, to: usize| power(&a[from * RATE / 10..to * RATE / 10]);
        // Nothing is left of the video before the user speaks, and they are as loud as before.
        assert!(part(&own.samples, 5, 35) < part(&mic, 5, 35) * 1e-3, "{} of {}", part(&own.samples, 5, 35), part(&mic, 5, 35));
        let kept = 10.0 * (part(&own.samples, 42, 68) / part(&user, 42, 68)).log10();
        assert!(kept.abs() < 2.0, "{kept} dB");
    }

    #[test]
    fn a_microphone_loses_a_little() {
        let secs = 9.0;
        let played = video(secs);
        let mic = mix(&[&room(&played, 0.5, 0.03), &hiss(secs, 0.0008)]);
        // From there on, everything seems to be heard before it was played.
        let (at, gone) = (RATE * 5 / 2, RATE / 12);
        let caught = [&mic[..at], &mic[at + gone..]].concat();
        let own = own(&caught, &all(played), 2).unwrap().samples;
        for part in [RATE / 5..at - RATE / 5, at + RATE / 2..RATE * 8] {
            let left = 10.0 * (power(&own[part.clone()]) / power(&caught[part])).log10();
            assert!(left < -20.0, "{left} dB of the video are left");
        }
    }

    #[test]
    fn long_recordings_are_cleaned_in_parts() {
        let secs = 14.0;
        let played = video(secs);
        // Somebody who breathes now and then.
        let says = [voice(1.5, 0.2, 110.0), vec![0.0; RATE / 2]].concat();
        let user = [vec![0.0; RATE * 3], says.repeat(4), vec![0.0; RATE * 3]].concat();
        let mic = mix(&[&room(&played, 0.5, 0.04), &user, &hiss(secs, 0.0008)]);
        let parts = voice::own_by(RATE * 8, &mic, &all(played), 1).unwrap().samples;
        // Nothing is missing or doubled where one part goes over into the next.
        for at in (3 * RATE..11 * RATE).step_by(says.len()) {
            let kept = 10.0 * (power(&parts[at..at + says.len()]) / power(&says)).log10();
            assert!(kept.abs() < 2.0, "after {} s: {kept} dB", at / RATE);
        }
        assert!(power(&parts[..RATE * 2]) < power(&mic[..RATE * 2]) * 1e-2);
    }

    #[test]
    fn a_busy_computer_loses_a_little() {
        let secs = 9.0;
        let played = video(secs);
        let mut user = vec![0f32; RATE * 9];
        user[RATE * 4..RATE * 7].copy_from_slice(&voice(3.0, 0.2, 110.0));
        let mic = mix(&[&room(&played, 0.5, 0.04), &user, &hiss(secs, 0.0008)]);
        // From there on, OpenDictate hears everything too early.
        let (at, gone) = (RATE * 5 / 2, RATE / 20);
        let caught = [&played[..at], &played[at + gone..], &vec![0.0; gone]].concat();
        let own = own(&mic, &all(caught), 2).unwrap().samples;
        let db = |a: &[f32], b: &[f32], part: Range<usize>| 10.0 * (power(&a[part.clone()]) / power(&b[part])).log10();
        let (before, after) = (db(&own, &mic, RATE / 5..at - RATE / 5), db(&own, &mic, at + RATE / 2..RATE * 7 / 2));
        assert!(before < -20.0 && after < -20.0, "of the video {before} dB and {after} dB are left");
        let kept = db(&own, &user, RATE * 4..RATE * 7);
        assert!(kept.abs() < 2.0, "{kept} dB");
    }

    #[test]
    fn whoever_connects_them_wants_it_written_down() {
        // The computer itself is chosen as the microphone.
        let played = video(6.0);
        let mic = [vec![0.0; 700], played[..played.len() - 700].iter().map(|v| v * 0.6).collect()].concat();
        assert!(own(&mic, &all(played.clone()), 1).is_none());
        // The same in a room is a video that nobody wants.
        assert!(own(&mix(&[&room(&played, 0.6, 0.044), &hiss(6.0, 0.0005)]), &all(played), 1).is_some());
    }

    #[test]
    fn nobody_listened_at_first() {
        let played = video(5.0);
        // Not at the beginning, and the last moment hasn't arrived yet.
        let missed = [0..RATE / 5, played.len() - RATE / 10..played.len()];
        let recorded = |from: usize| {
            let mut user = vec![0f32; played.len()];
            user[from..from + RATE * 2].copy_from_slice(&voice(2.0, 0.2, 110.0));
            let mic = mix(&[&room(&played, 0.5, 0.04), &user, &hiss(5.0, 0.0008)]);
            let mut samples = played.clone();
            missed.iter().for_each(|m| samples[m.clone()].fill(0.0));
            let own = own(&mic, &During { samples, missed: missed.to_vec() }, 1).unwrap().samples;
            let left = |part: Range<usize>| power(&own[part.clone()]) / power(&mic[part]);
            (left(0..RATE / 4), left(own.len() - RATE / 5..own.len()))
        };
        // The user is silent then, so that was the video.
        let (first, last) = recorded(RATE * 3 / 2);
        assert!(first < 1e-2 && last < 1e-2, "{first} and {last}");
        // They speak at once, or to the very end.
        let (first, last) = recorded(0);
        assert!(first > 0.3 && last < 1e-2, "{first} and {last}");
        let (first, last) = recorded(RATE * 3);
        assert!(first < 1e-2 && last > 0.3, "{first} and {last}");
    }

    #[test]
    fn a_video_alone_says_nothing() {
        let played = video(8.0);
        let mic = mix(&[&room(&played, 0.6, 0.05), &hiss(8.0, 0.0008)]);
        let own = own(&mic, &all(played), 1).unwrap();
        assert!(own.spoken < A_WORD, "{} s", own.spoken);
    }

    #[test]
    fn headphones_and_silence_change_nothing() {
        // Its own noise: that of the video is another one.
        let noise: Vec<f32> = hiss(5.0, 0.001).into_iter().rev().collect();
        let mic = mix(&[&voice(5.0, 0.2, 117.0), &noise]);
        assert!(own(&mic, &all(video(5.0)), 1).is_none());
        assert!(own(&mic, &all(vec![0.0; mic.len()]), 1).is_none());
        assert!(own(&[], &all(vec![]), 1).is_none());
        // Windows hears the chime of OpenDictate, and so may the microphone.
        let mut chime = vec![0f32; mic.len()];
        chime[1600..1600 + RATE / 4].copy_from_slice(&voice(0.25, 0.3, 784.0));
        assert!(own(&mix(&[&mic, &room(&chime, 0.3, 0.02)]), &all(chime), 1).is_none());
        // Somebody hears themselves in their headphones, a moment later.
        let late = RATE / 50;
        let back = [vec![0.0; late], mic[..mic.len() - late].to_vec()].concat();
        assert!(own(&mic, &all(back), 1).is_none());
    }

    #[test]
    fn sound_finds_its_time() {
        let begun = Instant::now();
        let at = |secs: f64| if secs < 0.0 { begun - Duration::from_secs_f64(-secs) } else { begun + Duration::from_secs_f64(secs) };
        let mut played = Played::default();
        assert!(!played.any() && played.since(begun, 100).is_none());
        // A tenth of a second at a time. The first piece arrives late, and then there is a break.
        for (i, arrives) in [0.38, 0.4, 0.5, 1.6, 1.7].into_iter().enumerate() {
            played.arrive(&vec![(i + 1) as f32; 1600], 16_000, at(arrives));
        }
        assert!(played.any());
        let all = played.since(begun, RATE * 2).unwrap();
        let value = |secs: f64| all.samples[(secs * RATE as f64) as usize];
        assert_eq!((value(0.15), value(0.25), value(0.35), value(0.45)), (0.0, 1.0, 2.0, 3.0));
        assert_eq!((value(0.6), value(1.4), value(1.55), value(1.65), value(1.8)), (0.0, 0.0, 4.0, 5.0, 0.0));
        // Whoever began later, or earlier, gets their part.
        assert_eq!(played.since(at(0.45), 1600).unwrap().samples[..800], [3.0; 800]);
        assert_eq!(played.since(at(0.45), 1600).unwrap().samples[810..], [0.0; 790]);
        assert!(played.since(at(3.0), 1600).is_none());
        // Something was playing before anybody listened, but not at 0.1 s any more.
        let missed = |from: Option<f64>, until: f64, began: f64| {
            let run = Run { began: at(0.2), samples: vec![1.0; RATE], resampler: Resampler::new(16_000) };
            let during = Played { runs: vec![run], missed: vec![(from.map(at), at(until))] }.since(at(began), RATE).unwrap();
            during.missed.into_iter().map(|m| (m.start, m.end)).collect::<Vec<_>>()
        };
        assert_eq!((missed(None, 0.12, 0.0), missed(Some(0.1), 0.12, 0.0)), (vec![(0, 3200)], vec![(1600, 3200)]));
        // On Windows nothing arrives until something plays. Whoever listened before the recording began hasn't missed anything,
        // but the last moment may still be on its way.
        assert_eq!((missed(None, -0.4, -0.5), missed(None, 0.2, 0.3)), (vec![(0, 1600)], vec![(RATE - 1600, RATE)]));
        assert!(all.missed.is_empty() && missed(None, 0.1, 0.5).is_empty());
        // The speakers run at another rate now.
        played.arrive(&vec![0.5; 4800], 48_000, at(1.8));
        assert!((played.since(at(1.75), 100).unwrap().samples[50] - 0.5).abs() < 0.05);
    }

    #[test]
    fn knows_whether_something_plays() {
        let stream = |n: u32, corked: &str, app: &str| format!("Sink Input #{n}\n\tDriver: PipeWire\n\tCorked: {corked}\n\tMute: no\n\tProperties:\n\t\tapplication.process.binary = \"{app}\"");
        assert!(!plays(""));
        assert!(!plays(&stream(1, "yes", "firefox")));
        assert!(!plays(&stream(1, "no", "opendictate")));
        assert!(plays(&[stream(1, "yes", "firefox"), stream(2, "no", "mpv")].join("\n\n")));
    }
}

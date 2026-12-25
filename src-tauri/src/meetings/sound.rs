//! The sound that is kept with a meeting: all tracks in one file, evenly loud, to listen to a
//! passage again.

use std::{
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read},
    path::Path,
};

use anyhow::Result;

use super::{
    capture::Track,
    flac, import,
    speech::{samples, RATE},
    store::SOUND,
};
use crate::files;

/// Writes the first `total` samples of the tracks to one FLAC file. Returns how loud it is from the
/// beginning to the end: a letter for each stretch, `a` for silence, `z` for the loudest.
pub fn keep(dir: &Path, tracks: &[Track], total: u64) -> Result<String> {
    let mut mix = Mix::open(dir, tracks, total)?;
    let tmp = dir.join("audio.tmp");
    let mut write = || -> Result<()> {
        flac::encode(&mut mix, total, BufWriter::new(files::private(&tmp)?))?;
        Ok(fs::rename(&tmp, dir.join(SOUND))?)
    };
    // Half a file is of no use, and may have taken the last room on the disk.
    write().inspect_err(|_| drop(fs::remove_file(&tmp)))?;
    Ok(mix.loudness.letters())
}

/// How loud the tracks are, as [`keep`] tells it, without keeping them.
pub fn listen(dir: &Path, tracks: &[Track], total: u64) -> Result<String> {
    let mut mix = Mix::open(dir, tracks, total)?;
    io::copy(&mut mix, &mut io::sink())?;
    Ok(mix.loudness.letters())
}

/// The same for a sound of `total` samples that was kept earlier.
pub fn levels(path: &Path, total: u64) -> Result<String> {
    let mut loudness = Loudness::new(total);
    import::read(path, &mut |pcm| {
        pcm.iter().for_each(|v| loudness.add(*v));
        Ok(())
    })?;
    Ok(loudness.letters())
}

/// Fewer letters for the same: enough for a small picture.
pub fn coarser(levels: &str, count: usize) -> String {
    let all = levels.as_bytes();
    if all.is_empty() || count == 0 {
        return String::new();
    }
    let letter = |i: usize| {
        let from = i * all.len() / count;
        let part = &all[from..((i + 1) * all.len() / count).max(from + 1)];
        char::from((part.iter().map(|b| usize::from(*b)).sum::<usize>() / part.len()) as u8)
    };
    (0..count).map(letter).collect()
}

/// Follows a sound and notes how loud it is.
struct Loudness {
    /// Samples in the whole.
    total: u64,
    at: u64,
    /// The sum of the squares of the current moment.
    energy: f32,
    /// For every stretch the sum of its moments, and how many there were.
    stretches: Vec<(f32, u32)>,
}

impl Loudness {
    /// More than a window has room for.
    const MOST: u64 = 600;
    /// Samples in a moment.
    const MOMENT: u64 = RATE as u64 / 20;

    fn new(total: u64) -> Self {
        let count = (total / Self::MOMENT).clamp(1, Self::MOST);
        Self { total: total.max(1), at: 0, energy: 0.0, stretches: vec![(0.0, 0); count as usize] }
    }

    fn add(&mut self, v: f32) {
        self.energy += v * v;
        self.at += 1;
        if self.at % Self::MOMENT == 0 {
            let count = self.stretches.len();
            let stretch = (self.at - Self::MOMENT) * count as u64 / self.total;
            let (sum, moments) = &mut self.stretches[(stretch as usize).min(count - 1)];
            *sum += (self.energy / Self::MOMENT as f32).sqrt();
            *moments += 1;
            self.energy = 0.0;
        }
    }

    fn letters(&self) -> String {
        let mean: Vec<f32> = self.stretches.iter().map(|(sum, n)| if *n == 0 { 0.0 } else { sum / *n as f32 }).collect();
        let mut sorted = mean.clone();
        sorted.sort_by(f32::total_cmp);
        // A bang doesn't make everything else quiet.
        let loud = sorted[(sorted.len() - 1) * 97 / 100].max(0.004);
        // To the ear, half the energy is not half as loud.
        mean.iter().map(|v| char::from(b'a' + ((v / loud).powf(0.6).min(1.0) * 25.0).round() as u8)).collect()
    }
}

/// Deletes the recording itself. Everything in it is written down by now.
pub fn drop_tracks(dir: &Path) {
    for t in [Track::Mic, Track::System] {
        let _ = fs::remove_file(t.path(dir));
    }
}

/// How much louder a track should be. Its loudest moments tell how loud speech is in it.
fn gain(path: &Path) -> io::Result<f32> {
    let mut file = BufReader::new(File::open(path)?);
    let mut buf = vec![0u8; samples(0.1) * 2];
    let mut levels = Vec::new();
    while file.read_exact(&mut buf).is_ok() {
        let sum: f32 = buf.chunks_exact(2).map(|b| (f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).powi(2)).sum();
        levels.push((sum / samples(0.1) as f32).sqrt());
    }
    levels.sort_by(f32::total_cmp);
    let speech = levels.get(levels.len() * 98 / 100).copied().unwrap_or(0.0);
    Ok(if speech < 0.002 { 1.0 } else { (0.09 / speech).clamp(0.2, 8.0) })
}

struct Mix {
    parts: Vec<(BufReader<File>, f32)>,
    left: u64,
    loudness: Loudness,
}

impl Mix {
    fn open(dir: &Path, tracks: &[Track], total: u64) -> io::Result<Self> {
        let mut parts = Vec::new();
        for t in tracks {
            parts.push((BufReader::new(File::open(t.path(dir))?), gain(&t.path(dir))?));
        }
        Ok(Self { parts, left: total, loudness: Loudness::new(total) })
    }
}

impl Read for Mix {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = (buf.len() / 2).min(self.left.min(RATE as u64) as usize);
        let mut sum = vec![0f32; count];
        for (file, gain) in &mut self.parts {
            let mut bytes = Vec::with_capacity(count * 2);
            // A track that ends early is silent from there on.
            file.take(count as u64 * 2).read_to_end(&mut bytes)?;
            for (s, b) in sum.iter_mut().zip(bytes.chunks_exact(2)) {
                *s += f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0 * *gain;
            }
        }
        for (s, b) in sum.iter().zip(buf.chunks_exact_mut(2)) {
            let v = limit(*s);
            self.loudness.add(v);
            b.copy_from_slice(&((v * 32_767.0) as i16).to_le_bytes());
        }
        self.left -= count as u64;
        Ok(count * 2)
    }
}

/// Bends what is too loud instead of cutting it off.
fn limit(v: f32) -> f32 {
    const KNEE: f32 = 0.8;
    if v.abs() <= KNEE { v } else { v.signum() * (KNEE + (1.0 - KNEE) * ((v.abs() - KNEE) / (1.0 - KNEE)).tanh()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_tracks_of_different_loudness() {
        let dir = std::env::temp_dir().join(format!("od-sound-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let write = |t: Track, secs: f32, level: f32, on: std::ops::Range<usize>| {
            let bytes: Vec<u8> = (0..samples(secs))
                .flat_map(|i| {
                    let v = if on.contains(&i) { (i as f32 * 0.3).sin() * level } else { 0.0 };
                    ((v * 32_767.0) as i16).to_le_bytes()
                })
                .collect();
            files::write_private(&t.path(&dir), &bytes).unwrap();
        };
        write(Track::Mic, 4.0, 0.02, 0..samples(1.0));
        // The second track ends early.
        write(Track::System, 3.0, 0.5, samples(2.0)..samples(3.0));
        // What can't be finished takes no room: only the tracks are there, and what was in the way.
        fs::create_dir(dir.join(SOUND)).unwrap();
        assert!(keep(&dir, &[Track::Mic, Track::System], samples(3.5) as u64).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        fs::remove_dir(dir.join(SOUND)).unwrap();
        let kept = keep(&dir, &[Track::Mic, Track::System], samples(3.5) as u64).unwrap();
        let mut reader = claxon::FlacReader::open(dir.join(SOUND)).unwrap();
        let back: Vec<f32> = reader.samples().map(|s| s.unwrap() as f32 / 32_768.0).collect();
        assert_eq!(back.len(), samples(3.5));
        let loud = |from: f32, to: f32| back[samples(from)..samples(to)].iter().fold(0f32, |m, v| m.max(v.abs()));
        let (quiet, silent, other) = (loud(0.2, 0.8), loud(1.2, 1.8), loud(2.2, 2.8));
        assert!((quiet / other - 1.0).abs() < 0.2 && quiet > 0.1, "{quiet} {other}");
        assert!(silent < 0.001 && loud(3.1, 3.5) < 0.001);
        // Seventy moments: loud for a second, silent for one, loud and silent again.
        assert_eq!(kept.len(), 70);
        assert!(kept[1..19].bytes().all(|b| b > b'v') && kept[41..59].bytes().all(|b| b > b'v'), "{kept}");
        assert!(kept[21..39].bytes().all(|b| b == b'a') && kept[61..].bytes().all(|b| b == b'a'), "{kept}");
        assert_eq!(levels(&dir.join(SOUND), samples(3.5) as u64).unwrap(), kept);
        assert_eq!(listen(&dir, &[Track::Mic, Track::System], samples(3.5) as u64).unwrap(), kept);
        let few = coarser(&kept, 7);
        assert!(few.len() == 7 && few.starts_with(|c| c > 'v') && few.ends_with('a'), "{few}");
        assert_eq!([coarser("", 7), coarser("az", 4), coarser("az", 0)], ["", "aazz", ""]);
        drop_tracks(&dir);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn limits_gently() {
        assert_eq!(limit(0.5), 0.5);
        assert!(limit(1.5) < 1.0 && limit(1.5) > limit(1.0) && limit(-3.0) >= -1.0);
    }
}

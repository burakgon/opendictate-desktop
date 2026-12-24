//! Reading recordings that were made with something else: a phone, a recorder, the meeting app.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
};

use anyhow::{anyhow, bail, Result};
use symphonia::core::{
    audio::SampleBuffer, codecs::CODEC_TYPE_NULL, errors::Error, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions,
    probe::Hint,
};

use super::speech::RATE;
use crate::audio::Resampler;

/// Takes 16 kHz samples, a few at a time.
pub type Out<'a> = &'a mut dyn FnMut(&[f32]) -> io::Result<()>;

/// What to offer when choosing a file.
pub const EXTENSIONS: &[&str] = &["m4a", "mp3", "wav", "mp4", "mov", "aac", "flac", "ogg", "opus", "webm", "aiff", "aif", "caf", "m4b", "mka", "mkv", "amr", "wma"];

/// Writes the sound of a file, or of a video, to `out`.
pub fn read(path: &Path, out: Out) -> Result<()> {
    let mut length = 0usize;
    let mut count = |pcm: &[f32]| {
        length += pcm.len();
        out(pcm)
    };
    let problem = match decode(path, &mut count) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    if length > RATE * 10 {
        // The end is damaged; what came before is worth having.
        log::warn!("{}: {problem:#}", path.display());
        return Ok(());
    }
    log::info!("{}: {problem:#}; asking the system to read it", path.display());
    convert(path, out).map_err(|e| {
        log::info!("{}: {e:#}", path.display());
        anyhow!("OpenDictate can't read this file ({problem}). Save it as M4A, MP3 or WAV first.")
    })
}

fn decode(path: &Path, out: Out) -> Result<()> {
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let source = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let probed = symphonia::default::get_probe().format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())?;
    let mut format = probed.format;
    let sound = |t: &&symphonia::core::formats::Track| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some();
    let track = format.tracks().iter().find(sound).ok_or_else(|| anyhow!("there is no sound in it"))?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &Default::default())?;
    let mut resampler: Option<Resampler> = None;
    let mut buffer: Option<SampleBuffer<f32>> = None;
    let (mut mono, mut pcm) = (Vec::new(), Vec::new());
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(Error::ResetRequired) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(a) => a,
            // A damaged packet is no reason to give up the rest.
            Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        let (spec, frames) = (*audio.spec(), audio.capacity() as u64);
        if buffer.as_ref().is_none_or(|b| b.capacity() < audio.capacity() * spec.channels.count()) {
            buffer = Some(SampleBuffer::new(frames, spec));
        }
        let Some(b) = buffer.as_mut() else { continue };
        b.copy_interleaved_ref(audio);
        let channels = spec.channels.count().max(1);
        mono.clear();
        mono.extend(b.samples().chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32));
        if resampler.as_ref().is_none_or(|r| r.rate() != spec.rate) {
            resampler = Some(Resampler::new(spec.rate));
        }
        pcm.clear();
        if let Some(r) = resampler.as_mut() {
            r.push(&mono, &mut pcm);
        }
        out(&pcm)?;
    }
}

/// For everything else there is `ffmpeg`, and on a Mac what macOS itself can read.
fn convert(path: &Path, out: Out) -> Result<()> {
    let rate = RATE.to_string();
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-v", "error", "-nostdin", "-i"]).arg(path).args(["-vn", "-ac", "1", "-ar", &rate, "-f", "s16le", "-"]);
    if pipe(ffmpeg, out).is_ok() {
        return Ok(());
    }
    if !cfg!(target_os = "macos") {
        bail!("ffmpeg isn't there or can't read it either");
    }
    let tmp = std::env::temp_dir().join(format!("opendictate-{}-{}.wav", std::process::id(), crate::history::now_ms()));
    let done = Command::new("/usr/bin/afconvert").args(["-f", "WAVE", "-d", &format!("LEI16@{rate}"), "-c", "1"]).arg(path).arg(&tmp).output();
    let result = done.map_err(Into::into).and_then(|o| {
        if o.status.success() { decode(&tmp, out) } else { Err(anyhow!("afconvert: {}", String::from_utf8_lossy(&o.stderr).trim())) }
    });
    let _ = std::fs::remove_file(tmp);
    result
}

/// Reads 16-bit samples from a program's output.
fn pipe(mut command: Command, out: Out) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut stdout = child.stdout.take().ok_or_else(|| anyhow!("no output"))?;
    let (mut bytes, mut length) = (Vec::new(), 0);
    loop {
        bytes.clear();
        let n = stdout.by_ref().take(64 * 1024).read_to_end(&mut bytes)?;
        if n == 0 {
            break;
        }
        length += n;
        let pcm: Vec<f32> = bytes.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).collect();
        out(&pcm)?;
    }
    if child.wait()?.success() && length > 0 { Ok(()) } else { Err(anyhow!("it failed")) }
}

/// What a recording may be called, and when it was made, going by the file.
pub fn about(path: &Path) -> (String, u64) {
    let name = path.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default();
    let ms = |t: io::Result<std::time::SystemTime>| t.ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_millis() as u64);
    // Copying a file makes one of the dates new.
    let dates = std::fs::metadata(path).map(|m| [ms(m.created()), ms(m.modified())]).unwrap_or_default();
    let made = dates.into_iter().flatten().filter(|t| *t > 0).min().unwrap_or_else(crate::history::now_ms);
    (name.trim().to_string(), made)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, secs: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.89).collect()
    }

    fn loudness(pcm: &[f32]) -> f32 {
        (pcm.iter().map(|v| v * v).sum::<f32>() / pcm.len() as f32).sqrt()
    }

    #[test]
    fn reads_what_people_have() {
        let dir = std::env::temp_dir().join(format!("od-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("New_Recording 4.wav");
        std::fs::write(&wav, crate::audio::encode_wav(&tone(44_100, 2.0), 44_100).unwrap()).unwrap();
        let check = |path: &Path| {
            let mut pcm = Vec::new();
            read(path, &mut |p| {
                pcm.extend_from_slice(p);
                Ok(())
            })
            .unwrap();
            let secs = pcm.len() as f32 / RATE as f32;
            assert!((secs - 2.0).abs() < 0.15, "{}: {secs} s", path.display());
            assert!((loudness(&pcm[8000..24_000]) - 0.629).abs() < 0.03, "{}", path.display());
        };
        check(&wav);
        #[cfg(target_os = "macos")]
        for (name, format) in [("a.m4a", ["m4af", "aac "]), ("b.m4a", ["m4af", "alac"]), ("c.aiff", ["AIFF", "BEI16"]), ("d.caf", ["caff", "ima4"])] {
            let path = dir.join(name);
            let done = Command::new("/usr/bin/afconvert").args(["-f", format[0], "-d", format[1]]).arg(&wav).arg(&path).status().unwrap();
            assert!(done.success(), "{name}");
            check(&path);
        }
        std::fs::write(dir.join("x.mp3"), "this is no music").unwrap();
        assert!(read(&dir.join("x.mp3"), &mut |_| Ok(())).unwrap_err().to_string().contains("M4A, MP3 or WAV"));
        let (name, made) = about(&wav);
        assert!(name == "New Recording 4" && crate::history::now_ms() - made < 60_000);
        let _ = std::fs::remove_dir_all(dir);
    }
}

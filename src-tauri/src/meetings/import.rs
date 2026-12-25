//! Reading recordings that were made with something else: a phone, a recorder, the meeting app.

use std::{
    fs::File,
    io::{self, Read, Write},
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

type Way = fn(&Path, Out) -> Result<()>;

/// Writes the sound of a file, or of a video, to `out`.
pub fn read(path: &Path, out: Out) -> Result<()> {
    read_with(if cfg!(target_os = "macos") { &[decode_apart, ffmpeg, afconvert] } else { &[decode_apart, ffmpeg] }, path, out)
}

/// Where one way of reading a file ends, the next one goes on.
fn read_with(ways: &[Way], path: &Path, out: Out) -> Result<()> {
    let mut length = 0usize;
    for way in ways {
        let (mut known, mut full) = (length, None);
        let result = way(path, &mut |pcm: &[f32]| {
            let skip = known.min(pcm.len());
            known -= skip;
            length += pcm.len() - skip;
            out(&pcm[skip..]).map_err(|e| {
                let kind = e.kind();
                full = Some(e);
                kind.into()
            })
        });
        if let Some(e) = full {
            return Err(e.into());
        }
        match result {
            Ok(()) => return Ok(()),
            Err(e) => log::info!("{}: {e:#}", path.display()),
        }
    }
    if length > RATE * 10 {
        log::warn!("{}: the end is damaged; what came before is worth having", path.display());
        return Ok(());
    }
    bail!("OpenDictate can't read this file, or there is no sound in it. Save it as M4A, MP3 or WAV first.")
}

/// What OpenDictate starts itself with, to read a file.
const DECODE: &str = "--decode";

/// A damaged file can bring the decoder down, and OpenDictate along with it, in the middle of a
/// meeting that is being recorded. So this happens in a process of its own.
fn decode_apart(path: &Path, out: Out) -> Result<()> {
    if cfg!(test) {
        return decode(path, out);
    }
    // Also when an update has replaced the file since this program was started.
    let this = if cfg!(target_os = "linux") { "/proc/self/exe".into() } else { std::env::current_exe()? };
    let mut command = Command::new(this);
    command.arg(DECODE).arg(path);
    pipe(command, out)
}

/// The other side of [`decode_apart`]: writes the sound to the standard output. Returns whether
/// that is what this process was started for.
pub fn serve() -> bool {
    let mut args = std::env::args_os().skip(1);
    let Some(path) = args.next().filter(|a| a == DECODE).and_then(|_| args.next()) else { return false };
    // Nobody needs to hear of a crash that was to be expected.
    std::panic::set_hook(Box::new(|_| std::process::exit(3)));
    let mut stdout = io::BufWriter::with_capacity(16 * 1024, io::stdout().lock());
    let written = decode(Path::new(&path), &mut |pcm| {
        pcm.iter().try_for_each(|v| stdout.write_all(&((v.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()))
    });
    if let Err(e) = written.and_then(|()| Ok(stdout.flush()?)) {
        eprintln!("{e:#}");
        std::process::exit(1);
    }
    true
}

/// A film for QuickTime, or one of its many relatives.
fn is_quicktime(path: &Path) -> bool {
    let mut head = [0u8; 8];
    let read = File::open(path).and_then(|mut f| f.read_exact(&mut head));
    read.is_ok() && [b"ftyp", b"moov", b"mdat", b"wide", b"free", b"skip"].iter().any(|t| head[4..] == **t)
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
    let (id, clock) = (track.id, track.codec_params.time_base);
    let codecs = symphonia::default::get_codecs();
    if codecs.get_codec(track.codec_params.codec).is_some_and(|c| c.short_name.starts_with("pcm")) && is_quicktime(path) {
        bail!("uncompressed sound in a film comes out wrong");
    }
    let mut decoder = codecs.make(&track.codec_params, &Default::default())?;
    let mut resampler: Option<Resampler> = None;
    let mut buffer: Option<SampleBuffer<f32>> = None;
    let (mut mono, mut pcm) = (Vec::new(), Vec::new());
    // Seconds that could not be read since the last ones that could, and whether there were any.
    let (mut missing, mut any) = (0f64, false);
    let end = |any: bool| if any { Ok(()) } else { Err(anyhow!("nothing in it can be read")) };
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => return end(any),
            Err(Error::ResetRequired) => return end(any),
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(a) => a,
            // A damaged packet is no reason to give up the rest.
            Err(Error::DecodeError(_) | Error::IoError(_) | Error::Unsupported(_)) => {
                let time = clock.map(|c| c.calc_time(packet.dur()));
                missing += time.map_or(0.0, |t| t.seconds as f64 + t.frac).min(1.0);
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        if missing > 0.0 {
            // What follows stays where it was.
            out(&vec![0.0; (std::mem::take(&mut missing) * RATE as f64) as usize])?;
        }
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
        any |= !pcm.is_empty();
        out(&pcm)?;
    }
}

/// Reads almost everything, where it is installed.
fn ffmpeg(path: &Path, out: Out) -> Result<()> {
    // An app that was opened from the Finder doesn't know where Homebrew puts things.
    let places: &[&str] = if cfg!(target_os = "macos") { &["ffmpeg", "/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"] } else { &["ffmpeg"] };
    for place in places {
        let mut command = crate::outside::command(place);
        // A file that is only a list of addresses is no recording.
        command.args(["-v", "error", "-nostdin", "-protocol_whitelist", "file", "-i"]).arg(path);
        command.args(["-vn", "-ac", "1", "-ar", &RATE.to_string(), "-f", "s16le", "-"]);
        match pipe(command, out) {
            Err(e) if e.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::NotFound) => {}
            done => return done,
        }
    }
    bail!("ffmpeg isn't installed")
}

/// What macOS itself can read.
fn afconvert(path: &Path, out: Out) -> Result<()> {
    let tmp = std::env::temp_dir().join(format!("opendictate-{}-{}.wav", std::process::id(), crate::history::now_ms()));
    let done = Command::new("/usr/bin/afconvert").args(["-f", "WAVE", "-d", &format!("LEI16@{RATE}"), "-c", "1"]).arg(path).arg(&tmp).output();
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
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut length = 0;
    let read = (|| -> Result<()> {
        let mut stdout = child.stdout.take().ok_or_else(|| anyhow!("no output"))?;
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            let n = stdout.by_ref().take(64 * 1024).read_to_end(&mut bytes)?;
            if n == 0 {
                return Ok(());
            }
            length += n;
            let pcm: Vec<f32> = bytes.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).collect();
            out(&pcm)?;
        }
    })();
    if read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    read?;
    if status.success() && length > 0 { Ok(()) } else { Err(anyhow!("{name}: {status}")) }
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
    fn one_reader_goes_on_where_another_ends() {
        let part = |_: &Path, out: Out| {
            out(&[0.1; RATE * 5])?;
            bail!("damaged")
        };
        let whole = |_: &Path, out: Out| -> Result<()> {
            // In pieces that don't fit the ones before.
            (0..80).try_for_each(|_| Ok(out(&[0.2; RATE / 10])?))
        };
        let read = |ways: &[Way]| {
            let mut pcm = Vec::new();
            let done = read_with(ways, Path::new("x"), &mut |p| {
                pcm.extend_from_slice(p);
                Ok(())
            });
            (done.is_ok(), pcm.iter().filter(|v| **v == 0.1).count() / RATE, pcm.len() / RATE)
        };
        assert_eq!(read(&[part, whole]), (true, 5, 8));
        assert_eq!(read(&[whole, part]), (true, 0, 8));
        assert_eq!(read(&[part, part]), (false, 5, 5));
        // What is missing at the end of a longer one is no reason to give up all of it.
        let long = |_: &Path, out: Out| {
            out(&[0.1; RATE * 12])?;
            bail!("damaged")
        };
        assert_eq!(read(&[long, part]), (true, 12, 12));
        // A full disk is another matter.
        let full = read_with(&[whole, whole], Path::new("x"), &mut |_| Err(io::ErrorKind::StorageFull.into())).unwrap_err();
        assert_eq!(full.downcast_ref::<io::Error>().unwrap().kind(), io::ErrorKind::StorageFull);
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

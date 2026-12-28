//! The sound of a meeting as a file that other programs play.

use std::{
    fs::{self, File},
    io::{BufWriter, Seek, SeekFrom, Write},
    path::Path,
    process::{Command, Stdio},
};

use anyhow::{anyhow, bail, Context, Result};
use rusty_mp3::{Mp3Encoder, Mp3EncoderConfig};

use super::End;
use crate::meetings::{import, speech::RATE};

/// Plenty for one voice after the other at 16 kHz.
const MP3_KBPS: u32 = 64;
/// The most that AAC takes for this.
const AAC_BPS: &str = "48000";

/// Which kinds of sound this computer can write.
pub fn sounds() -> Vec<End> {
    let m4a = cfg!(target_os = "macos") || ffmpeg().is_some();
    m4a.then_some(End::M4a).into_iter().chain([End::Mp3, End::Wav, End::Flac]).collect()
}

/// Writes the sound that is kept with a meeting to `to`.
pub fn sound(flac: &Path, to: &Path, end: End) -> Result<()> {
    if fs::metadata(flac).with_context(|| "The sound of this meeting isn’t there any more")?.len() == 0 {
        bail!("There is no sound in this meeting.");
    }
    let name = to.file_name().ok_or_else(|| anyhow!("{} is no file", to.display()))?.to_string_lossy();
    // Whoever opens the folder in the meantime doesn't take half a file for a whole one.
    let tmp = to.with_file_name(format!(".{}-{}.tmp", name.chars().take(40).collect::<String>(), std::process::id()));
    let written = match end {
        End::Flac => fs::copy(flac, &tmp).map(drop).map_err(Into::into).and_then(|()| Ok(allow(&tmp)?)),
        End::Wav => wav(flac, &tmp),
        End::Mp3 => mp3(flac, &tmp),
        End::M4a => m4a(flac, &tmp),
        _ => Err(anyhow!("A {} file has no sound in it.", end.ext())),
    };
    written.and_then(|()| Ok(fs::rename(&tmp, to)?)).inspect_err(|_| drop(fs::remove_file(&tmp)))
}

/// The recording is private to the user, and so would be a copy of it. This one is to be passed on.
fn allow(_file: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(_file, fs::Permissions::from_mode(0o644))?;
    }
    Ok(())
}

fn wav(flac: &Path, to: &Path) -> Result<()> {
    let spec = hound::WavSpec { channels: 1, sample_rate: RATE as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut out = hound::WavWriter::create(to, spec)?;
    import::read(flac, &mut |pcm| {
        pcm.iter().try_for_each(|v| out.write_sample((v * 32_768.0).round() as i16)).map_err(|e| match e {
            hound::Error::IoError(e) => e,
            e => std::io::Error::other(e),
        })
    })?;
    Ok(out.finalize()?)
}

fn mp3(flac: &Path, to: &Path) -> Result<()> {
    let mut out = BufWriter::new(File::create(to)?);
    let mut encoder = Mp3Encoder::new(Mp3EncoderConfig { bitrate_kbps: MP3_KBPS, vbr_quality: None });
    let mut first = None;
    let mut pass_on = |encoder: &mut Mp3Encoder| -> std::io::Result<()> {
        while let Ok(packet) = encoder.next_packet() {
            first.get_or_insert(packet.len());
            out.write_all(&packet)?;
        }
        Ok(())
    };
    import::read(flac, &mut |pcm| {
        encoder.push_pcm_f32(pcm, 1, RATE as u32).map_err(std::io::Error::other)?;
        pass_on(&mut encoder)
    })?;
    encoder.finish();
    pass_on(&mut encoder)?;
    // How long it is stands at the beginning, and is only known now.
    if let Some(head) = encoder.lame_tag_frame().filter(|h| first == Some(h.len())) {
        out.seek(SeekFrom::Start(0))?;
        out.write_all(head)?;
    }
    Ok(out.flush()?)
}

fn m4a(flac: &Path, to: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("/usr/bin/afconvert");
        command.args(["-f", "m4af", "-d", "aac", "-b", AAC_BPS]).arg(flac).arg(to);
        match run(command) {
            Ok(()) => return Ok(()),
            Err(e) => log::warn!("{e:#}"),
        }
    }
    let Some(ffmpeg) = ffmpeg() else { bail!("To save M4A on this computer, ffmpeg has to be installed. MP3 works without it.") };
    let mut command = crate::outside::command(ffmpeg);
    command.args(["-v", "error", "-nostdin", "-y", "-i"]).arg(flac);
    command.args(["-c:a", "aac", "-b:a", AAC_BPS, "-movflags", "+faststart", "-f", "ipod"]).arg(to);
    run(command)
}

fn run(mut command: Command) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let name = command.get_program().to_string_lossy().into_owned();
    let done = command.stdin(Stdio::null()).stdout(Stdio::null()).output().with_context(|| name.clone())?;
    if done.status.success() { Ok(()) } else { Err(anyhow!("{name}: {}", String::from_utf8_lossy(&done.stderr).trim())) }
}

/// Where ffmpeg is, if it is installed. It isn't started for that.
fn ffmpeg() -> Option<&'static str> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let there = |place: &&&str| {
        let file = format!("{place}{}", std::env::consts::EXE_SUFFIX);
        // A path that is whole stays as it is when it is joined to another.
        std::env::split_paths(&path).chain(["/".into()]).any(|dir| dir.is_absolute() && dir.join(&file).is_file())
    };
    import::FFMPEG.iter().find(there).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meetings::flac;

    fn listen(path: &Path) -> Vec<f32> {
        let mut pcm = Vec::new();
        import::read(path, &mut |p| {
            pcm.extend_from_slice(p);
            Ok(())
        })
        .unwrap();
        pcm
    }

    #[test]
    fn export_writes_sound() {
        let dir = std::env::temp_dir().join(format!("od-export-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // Three seconds: a tone, silence, a higher tone.
        let tone = |i: usize| match i / RATE {
            0 => (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5,
            1 => 0.0,
            _ => (i as f32 * 3000.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.3,
        };
        let pcm: Vec<f32> = (0..3 * RATE).map(tone).collect();
        let bytes: Vec<u8> = pcm.iter().flat_map(|v| ((v * 32_767.0) as i16).to_le_bytes()).collect();
        let kept = dir.join("audio.flac");
        flac::encode(&bytes[..], pcm.len() as u64, File::create(&kept).unwrap()).unwrap();
        let mut kinds = sounds();
        assert!(kinds.contains(&End::Mp3) && kinds.contains(&End::Wav) && kinds.contains(&End::Flac));
        kinds.retain(|k| *k != End::M4a || cfg!(target_os = "macos"));
        for end in kinds {
            let to = dir.join(format!("Çıkış: 会議.{}", end.ext()).replace(':', ""));
            // What was there before is replaced.
            fs::write(&to, "old").unwrap();
            sound(&kept, &to, end).unwrap();
            let back = listen(&to);
            assert!(back.len().abs_diff(pcm.len()) < RATE / 5, "{end:?}: {} samples", back.len());
            let loud = |from: usize| (back[from..from + RATE / 2].iter().map(|v| v * v).sum::<f32>() / (RATE / 2) as f32).sqrt();
            let levels = [loud(RATE / 4), loud(RATE * 5 / 4), loud(RATE * 9 / 4)];
            assert!((levels[0] - 0.353).abs() < 0.03 && levels[1] < 0.01 && (levels[2] - 0.212).abs() < 0.03, "{end:?}: {levels:?}");
            println!("{end:?}: {} bytes, {levels:?}", fs::metadata(&to).unwrap().len());
        }
        // What can't be written leaves nothing behind.
        let count = || fs::read_dir(&dir).unwrap().count();
        let before = count();
        assert!(sound(&kept, &dir.join("a.pdf"), End::Pdf).is_err());
        assert!(sound(&dir.join("none.flac"), &dir.join("a.wav"), End::Wav).is_err());
        assert_eq!(count(), before);
        let _ = fs::remove_dir_all(dir);
    }
}

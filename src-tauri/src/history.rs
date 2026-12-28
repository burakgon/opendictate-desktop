//! Local history of dictations and commands, plus lifetime statistics.

use std::{fs, path::PathBuf};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: u64,
    /// Unix time in milliseconds.
    pub ts: u64,
    /// "dictation" | "command" | "action"
    pub kind: String,
    /// Text that was inserted.
    pub text: String,
    /// Raw speech-to-text output (the instruction, for commands).
    pub transcript: String,
    pub selection: Option<String>,
    pub audio_secs: f32,
    pub latency_ms: u64,
    pub stt_model: String,
    pub llm_model: Option<String>,
    pub words: usize,
    pub inserted: bool,
    /// Application the text was typed into, when known.
    pub app: Option<String>,
    /// The sound is kept, too: to listen to it, or to have it written down by another model.
    pub sound: bool,
    /// Where the model is that wrote it down.
    pub stt_provider: String,
    /// What was made of the same words, when there is more than one text: the first is what was typed.
    pub versions: Vec<Version>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Version {
    pub provider: String,
    pub model: String,
    pub text: String,
    pub transcript: String,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            id: 0,
            ts: 0,
            kind: "dictation".into(),
            text: String::new(),
            transcript: String::new(),
            selection: None,
            audio_secs: 0.0,
            latency_ms: 0,
            stt_model: String::new(),
            llm_model: None,
            words: 0,
            inserted: true,
            app: None,
            sound: false,
            stt_provider: String::new(),
            versions: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Stats {
    pub words: u64,
    pub audio_secs: f64,
    pub dictations: u64,
    pub commands: u64,
    /// Sum of processing latency, for the average.
    pub latency_ms_total: u64,
    pub first_use: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Store {
    stats: Stats,
    entries: Vec<Entry>,
}

pub struct History {
    path: PathBuf,
    store: Mutex<Store>,
    /// Those that were deleted since OpenDictate has been running. They can be brought back for a while.
    gone: Mutex<Vec<Entry>>,
}

/// So many that were deleted can be brought back.
const BACK: usize = 5;
const DAY: u64 = 24 * 3600 * 1000;

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn count_words(text: &str) -> usize {
    text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

impl History {
    pub fn load(path: PathBuf) -> Self {
        let store = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { path, store: Mutex::new(store), gone: Mutex::default() }
    }

    fn persist(&self, store: &Store) {
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let tmp = self.path.with_extension("json.tmp");
        if let Ok(text) = serde_json::to_string(store) {
            if fs::write(&tmp, text).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
                }
                let _ = fs::rename(&tmp, &self.path);
            }
        }
    }

    pub fn add(&self, mut entry: Entry, keep: bool, limit: usize) -> Entry {
        let mut store = self.store.lock();
        entry.ts = now_ms();
        entry.id = entry.ts;
        if let Some(last) = store.entries.first() {
            if entry.id <= last.id {
                entry.id = last.id + 1;
            }
        }
        entry.words = count_words(&entry.text);
        let s = &mut store.stats;
        if s.first_use == 0 {
            s.first_use = entry.ts;
        }
        s.words += entry.words as u64;
        s.audio_secs += entry.audio_secs as f64;
        s.latency_ms_total += entry.latency_ms;
        if entry.kind == "dictation" {
            s.dictations += 1;
        } else {
            s.commands += 1;
        }
        if keep {
            store.entries.insert(0, entry.clone());
            store.entries.truncate(limit.max(1));
        }
        self.persist(&store);
        entry
    }

    pub fn list(&self) -> Vec<Entry> {
        self.store.lock().entries.clone()
    }

    pub fn get(&self, id: u64) -> Option<Entry> {
        self.store.lock().entries.iter().find(|e| e.id == id).cloned()
    }

    pub fn delete(&self, id: u64) {
        let mut store = self.store.lock();
        let Some(at) = store.entries.iter().position(|e| e.id == id) else { return };
        let entry = store.entries.remove(at);
        self.persist(&store);
        let mut gone = self.gone.lock();
        gone.insert(0, entry);
        while gone.len() > BACK {
            let _ = gone.pop().map(|old| fs::remove_file(self.sound_path(old.id)));
        }
    }

    /// Takes back that it was deleted.
    pub fn restore(&self, id: u64) -> bool {
        let mut store = self.store.lock();
        let mut gone = self.gone.lock();
        let Some(at) = gone.iter().position(|e| e.id == id) else { return false };
        let entry = gone.remove(at);
        let at = store.entries.partition_point(|e| e.id > entry.id);
        store.entries.insert(at, entry);
        self.persist(&store);
        true
    }

    /// Deletes several for good, or all of them.
    pub fn forget(&self, ids: Option<&[u64]>) {
        let mut store = self.store.lock();
        let goes = |e: &Entry| ids.is_none_or(|ids| ids.contains(&e.id));
        let all: Vec<u64> = store.entries.iter().filter(|e| goes(e)).map(|e| e.id).collect();
        store.entries.retain(|e| !goes(e));
        self.persist(&store);
        // Whatever else was deleted a moment ago can still come back.
        self.gone.lock().retain(|e| !goes(e));
        for id in all {
            let _ = fs::remove_file(self.sound_path(id));
        }
        self.drop_strays(&store);
    }

    /// Changes one that is still there.
    pub fn change(&self, id: u64, f: impl FnOnce(&mut Entry)) -> Option<Entry> {
        let mut store = self.store.lock();
        let e = store.entries.iter_mut().find(|e| e.id == id)?;
        f(e);
        e.words = count_words(&e.text);
        let e = e.clone();
        self.persist(&store);
        Some(e)
    }

    // -----------------------------------------------------------------------------------------
    // Their sound
    // -----------------------------------------------------------------------------------------

    fn sounds(&self) -> PathBuf {
        self.path.with_file_name("dictations")
    }

    fn sound_path(&self, id: u64) -> PathBuf {
        self.sounds().join(format!("{id}.flac"))
    }

    /// Keeps the sound of a dictation, from the WAV file that was written down.
    pub fn keep_sound(&self, id: u64, wav: &[u8]) -> anyhow::Result<()> {
        let sound = crate::audio::decode_wav(wav)?;
        let pcm: Vec<u8> = sound.samples.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()).collect();
        let mut flac = Vec::new();
        crate::meetings::flac::encode(pcm.as_slice(), sound.samples.len() as u64, &mut flac)?;
        Ok(crate::files::write_private(&self.sound_path(id), &flac)?)
    }

    /// The sound of one of them, as a WAV file.
    pub fn sound(&self, id: u64) -> anyhow::Result<Vec<u8>> {
        // Only what is in the list: `id` comes from the window.
        self.get(id).filter(|e| e.sound).ok_or_else(|| anyhow::anyhow!("The sound of this dictation was deleted."))?;
        let mut pcm = Vec::new();
        crate::meetings::import::read(&self.sound_path(id), &mut |part| {
            pcm.extend_from_slice(part);
            Ok(())
        })
        .map_err(|_| anyhow::anyhow!("The sound of this dictation can’t be read any more."))?;
        crate::audio::encode_wav(&pcm, crate::audio::TARGET_RATE)
    }

    /// Deletes the sounds that have been kept long enough, and those that belong to nothing.
    pub fn sweep(&self, days: u32, now: u64) -> bool {
        let mut store = self.store.lock();
        let over = |e: &Entry| e.sound && e.ts + u64::from(days) * DAY <= now;
        // Also of those that were deleted and could still come back.
        self.gone.lock().iter_mut().filter(|e| over(e)).for_each(|e| e.sound = false);
        let mut changed = false;
        for e in store.entries.iter_mut().filter(|e| over(e)) {
            e.sound = false;
            changed = true;
        }
        if changed {
            self.persist(&store);
        }
        self.drop_strays(&store);
        changed
    }

    fn drop_strays(&self, store: &Store) {
        let gone = self.gone.lock();
        let kept: std::collections::HashSet<PathBuf> = store.entries.iter().chain(gone.iter()).filter(|e| e.sound).map(|e| self.sound_path(e.id)).collect();
        for file in fs::read_dir(self.sounds()).into_iter().flatten().flatten().map(|f| f.path()) {
            if !kept.contains(&file) {
                let _ = fs::remove_file(file);
            }
        }
    }

    pub fn stats(&self) -> Stats {
        self.store.lock().stats.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_words() {
        assert_eq!(count_words("Hello, world - this is   a test."), 6);
        assert_eq!(count_words(""), 0);
    }

    #[test]
    fn add_and_limit() {
        let dir = std::env::temp_dir().join(format!("od-hist-{}", std::process::id()));
        let h = History::load(dir.join("history.json"));
        for i in 0..5 {
            h.add(Entry { text: format!("entry {i}"), ..Default::default() }, true, 3);
        }
        assert_eq!(h.list().len(), 3);
        assert_eq!(h.stats().words, 10);
        assert_eq!(h.stats().dictations, 5);
        let h2 = History::load(dir.join("history.json"));
        assert_eq!(h2.list().len(), 3);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn keeps_the_sound_for_a_while() {
        let dir = std::env::temp_dir().join(format!("od-hist-sound-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let h = History::load(dir.join("history.json"));
        let wav = crate::audio::encode_wav(&(0..16_000).map(|i| (i as f32 * 0.1).sin() * 0.3).collect::<Vec<_>>(), 16_000).unwrap();
        let say = |text: &str| {
            let e = h.add(Entry { text: text.into(), sound: true, ..Default::default() }, true, 100);
            h.keep_sound(e.id, &wav).unwrap();
            e.id
        };
        let (a, b) = (say("one"), say("two"));
        let back = crate::audio::decode_wav(&h.sound(a).unwrap()).unwrap();
        assert!(back.samples.len() == 16_000 && back.samples.iter().any(|v| *v > 0.28));
        // It can be taken back, with its sound and in its place.
        h.delete(a);
        assert!(h.sound(a).is_err() && !h.sweep(7, now_ms()) && h.restore(a) && !h.restore(a));
        assert!(h.sound(a).is_ok());
        assert_eq!(h.list().iter().map(|e| e.id).collect::<Vec<_>>(), [b, a]);
        // After its days are over only the text is left.
        assert!(h.sweep(7, now_ms() + 8 * DAY) && h.sound(b).is_err());
        assert_eq!((h.list().len(), fs::read_dir(h.sounds()).unwrap().count()), (2, 0));
        // Those that are gone for good leave the others alone, and what was deleted keeps its sound no longer than the rest.
        let (c, d) = (say("three"), say("four"));
        h.delete(c);
        h.forget(Some(&[d]));
        assert!(h.sound(d).is_err() && fs::read_dir(h.sounds()).unwrap().count() == 1);
        h.sweep(0, now_ms());
        assert!(fs::read_dir(h.sounds()).unwrap().count() == 0 && h.restore(c) && h.sound(c).is_err());
        let c = say("five");
        h.forget(None);
        assert!(h.list().is_empty() && !h.restore(c) && fs::read_dir(h.sounds()).unwrap().count() == 0);
        assert_eq!(h.stats().dictations, 5);
        let _ = fs::remove_dir_all(dir);
    }
}

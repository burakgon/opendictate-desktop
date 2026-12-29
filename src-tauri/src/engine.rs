//! The dictation engine: a small state machine driven by hotkeys, tray/CLI triggers and timers.
//!
//! ```text
//!   Idle ──press──▶ Recording ──release/press──▶ Idle  (+ a processing task in flight)
//!                       │
//!                       └── Esc / interrupted ──▶ Idle (cancelled)
//! ```
//!
//! Recording is exclusive, but processing is not: you can start the next dictation while the
//! previous one is still being transcribed. Results are inserted strictly in the order they
//! were spoken, and all clipboard/keyboard work is serialised.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use anyhow::{anyhow, Result};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

use crate::{
    active_app,
    audio::{self, Captured, Recorder, Sound},
    chatgpt,
    history::{self, Entry, History},
    hotkeys::{HotkeyEvent, Slot},
    llm::Llm,
    meetings::{self, Meetings},
    output::{InsertOutcome, Output},
    overlay,
    playing::{self, During, Meanwhile, Played},
    providers::{self, msg, ChatOptions, Endpoint, Reasoning, SttRequest},
    history::Version,
    live,
    settings::{HotkeyMode, ModelRef, Playing, SelectionMethod, Settings, Tone},
    tray,
    words::{self, Word},
};

#[derive(Debug, Clone)]
pub enum Trigger {
    ToggleDictate,
    ToggleCommand,
    Stop,
    Cancel,
    QuickAction(String),
    /// Re-run the last recording whose transcription failed.
    Retry,
}

#[derive(Debug)]
pub enum Input {
    Hotkey(HotkeyEvent),
    Trigger(Trigger),
    Timer { session: u64, kind: TimerKind },
}

#[derive(Debug, Clone, Copy)]
pub enum TimerKind {
    Feedback,
    HoldThreshold,
    MaxDuration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Dictate,
    Command,
    /// Shared key is held; becomes Command once held past the threshold.
    Pending,
    Action,
}

#[derive(Debug, Clone)]
struct Session {
    id: u64,
    slot: Option<Slot>,
    mode: Mode,
    started: Instant,
    key_down: bool,
    latched: bool,
    feedback: bool,
    key_mode: HotkeyMode,
}

enum Phase {
    Idle,
    Recording(Session),
}

/// Hands out insertion turns so results are typed in the order they were recorded.
#[derive(Default)]
struct Turnstile {
    next_ticket: AtomicU64,
    /// (ticket being served, tickets finished early)
    state: Mutex<(u64, std::collections::BTreeSet<u64>)>,
    notify: tokio::sync::Notify,
}

impl Turnstile {
    fn take(&self) -> u64 {
        self.next_ticket.fetch_add(1, Ordering::SeqCst)
    }

    async fn wait(&self, ticket: u64) {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.state.lock().0 >= ticket {
                return;
            }
            notified.await;
        }
    }

    fn release(&self, ticket: u64) {
        {
            let mut st = self.state.lock();
            if st.0 == ticket {
                st.0 += 1;
                loop {
                    let serving = st.0;
                    if !st.1.remove(&serving) {
                        break;
                    }
                    st.0 += 1;
                }
            } else if ticket > st.0 {
                st.1.insert(ticket);
            }
        }
        self.notify.notify_waiters();
    }
}

/// A processing task's place in the insertion queue; released when dropped.
struct Turn {
    ticket: u64,
    stile: Arc<Turnstile>,
}

impl Turn {
    async fn wait(&self) {
        self.stile.wait(self.ticket).await
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.stile.release(self.ticket);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// idle | recording | processing | done | error | cancelled | notice
    pub phase: &'static str,
    pub mode: Mode,
    pub message: Option<String>,
    pub preview: Option<String>,
    pub session: u64,
    /// Characters of selected text a command operates on. `None`: that isn't known yet.
    pub selection_chars: Option<usize>,
    /// Pipeline step while processing: transcribing | thinking | inserting
    pub step: Option<&'static str>,
    /// The recording was kept and can be retried.
    pub retryable: bool,
    /// A second line under the message, for `notice`.
    pub detail: Option<String>,
    /// What a `notice` is about: "recording", "error" or "done".
    pub about: &'static str,
    /// What clicking on it does.
    pub act: Option<Act>,
    /// While recording: how to end it, for whoever hasn't done that often.
    pub hint: Option<String>,
    /// While processing: what was said, and what is typed for it.
    pub words: Vec<Word>,
    /// While recording: what was understood so far. The last of them can still change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// Only macOS tells when a call begins.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    RecordCall,
    /// Opens a page of the window.
    Show(String),
    /// Transcribes the recording that was kept.
    Retry,
    /// A name that was learned is forgotten again.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Unlearn(String),
    /// Ends what is being recorded, and types nothing.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Cancel,
    /// Music and videos may be heard, to keep them out of the text.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    HearPlaying,
}

/// Something to say that isn't about dictating.
#[derive(Debug, Clone, Default)]
pub struct Notice {
    pub text: String,
    pub detail: Option<String>,
    /// A recording has begun.
    pub recording: bool,
    pub error: bool,
    pub act: Option<Act>,
}

/// A WAV file, and how many seconds it goes on for.
type Recording = (Arc<Vec<u8>>, f32);

/// A recording after resampling and trimming. If something was taken out of it, because it was playing, the whole one is
/// there as well: maybe it was the user after all.
enum Prepared {
    Speech(Recording, Option<Recording>),
    /// Only background noise, or only what was playing.
    Silent(Option<Recording>),
    /// Digital silence: the microphone is probably muted.
    Muted,
}

/// A recording that is kept so it can be retried.
#[derive(Clone)]
struct KeptJob {
    id: u64,
    wav: Arc<Vec<u8>>,
    secs: f32,
    mode: Mode,
    /// It couldn't be written down. Otherwise only the computer seemed to speak in it.
    failed: bool,
}

/// The last of them.
#[derive(Default)]
struct Kept(Option<KeptJob>);

impl Kept {
    /// Whatever couldn't be written down matters more than what may have been a video. Dictations can overtake each other.
    fn keep(&mut self, job: KeptJob) {
        if self.0.as_ref().is_none_or(|k| (k.failed, k.id) < (job.failed, job.id)) {
            self.0 = Some(job);
        }
    }

    /// This one was written down. Then nobody misses the ones before it.
    fn written(&mut self, id: u64) {
        self.0.take_if(|k| k.id <= id);
    }
}

pub struct Engine {
    app: AppHandle,
    pub settings: Arc<RwLock<Settings>>,
    recorder: Arc<Recorder>,
    /// What is done about music and videos while somebody dictates.
    meanwhile: Mutex<Option<Meanwhile>>,
    pub output: Arc<Output>,
    pub llm: Llm,
    pub history: Arc<History>,
    phase: Mutex<Phase>,
    tx: mpsc::UnboundedSender<Input>,
    next_id: AtomicU64,
    held: Mutex<HashSet<Slot>>,
    /// Which bindings consist only of modifiers (their feedback is delayed slightly so that
    /// ordinary shortcuts like Ctrl+C don't flash the overlay).
    pub modifier_only: RwLock<HashMap<Slot, bool>>,
    last_status: Mutex<Option<Status>>,
    /// Set while the settings UI records a new shortcut.
    pub paused: AtomicBool,
    /// Processing tasks in flight, by session.
    inflight: Mutex<HashMap<u64, tokio::task::AbortHandle>>,
    turns: Arc<Turnstile>,
    /// Serialises everything that touches the clipboard or presses keys.
    io_lock: tokio::sync::Mutex<()>,
    kept: Mutex<Kept>,
    /// Cleaning up didn't work the last time, and the user knows.
    unpolished: AtomicBool,
    /// When somebody last dictated something, in milliseconds since 1970. 0: not yet.
    used: AtomicU64,
    /// Escape is registered as a global shortcut while busy (macOS / Windows).
    #[cfg(not(target_os = "linux"))]
    escape_grabbed: AtomicBool,
}

/// How often the strip tells how to end a dictation.
const TOLD: u64 = 3;
const FEEDBACK_DELAY_MS: u64 = 130;
/// How long it takes to hear that a dictation begins.
const CHIME_MS: u64 = 260;
/// A second tap within this time after the first one starts a voice command instead.
const DOUBLE_TAP_MS: u64 = 450;

impl Engine {
    pub fn new(
        app: AppHandle,
        settings: Arc<RwLock<Settings>>,
        history: Arc<History>,
        llm: Llm,
    ) -> (Arc<Self>, mpsc::UnboundedReceiver<Input>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let engine = Arc::new(Self {
            app,
            settings,
            recorder: Arc::new(Recorder::new()),
            meanwhile: Mutex::new(None),
            output: Arc::new(Output::new()),
            llm,
            history,
            phase: Mutex::new(Phase::Idle),
            tx,
            next_id: AtomicU64::new(1),
            held: Mutex::new(HashSet::new()),
            modifier_only: RwLock::new(HashMap::new()),
            last_status: Mutex::new(None),
            paused: AtomicBool::new(false),
            inflight: Mutex::new(HashMap::new()),
            turns: Arc::new(Turnstile::default()),
            io_lock: tokio::sync::Mutex::new(()),
            kept: Mutex::default(),
            unpolished: AtomicBool::new(false),
            used: AtomicU64::new(0),
            #[cfg(not(target_os = "linux"))]
            escape_grabbed: AtomicBool::new(false),
        });
        (engine, rx)
    }

    pub fn sender(&self) -> mpsc::UnboundedSender<Input> {
        self.tx.clone()
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.llm.http
    }

    pub fn recorder(&self) -> &Arc<Recorder> {
        &self.recorder
    }

    pub fn last_status(&self) -> Option<Status> {
        self.last_status.lock().clone()
    }

    pub fn send(&self, input: Input) {
        let _ = self.tx.send(input);
    }

    /// Runs the event loop until the channel closes.
    pub async fn run(self: Arc<Self>, mut rx: mpsc::UnboundedReceiver<Input>) {
        while let Some(input) = rx.recv().await {
            let engine = self.clone();
            tokio::task::block_in_place(|| engine.handle(input));
        }
    }

    fn sound(&self, sound: Sound) {
        let s = self.settings.read();
        if s.audio.sounds {
            audio::play(sound, s.audio.sound_volume);
        }
    }

    fn recording_id(&self) -> Option<u64> {
        match &*self.phase.lock() {
            Phase::Recording(s) => Some(s.id),
            Phase::Idle => None,
        }
    }

    /// Something is being dictated, or on its way into a text.
    pub fn busy(&self) -> bool {
        self.recording_id().is_some() || !self.inflight.lock().is_empty()
    }

    /// When somebody last dictated something, since OpenDictate has been running.
    pub fn used(&self) -> Option<u64> {
        Some(self.used.load(Ordering::Relaxed)).filter(|at| *at > 0)
    }

    /// The last recording is kept to try it again.
    pub fn can_retry(&self) -> bool {
        self.kept.lock().0.is_some()
    }

    /// Something the user said couldn't be written down. It is only kept until OpenDictate ends.
    pub fn owes_words(&self) -> bool {
        self.kept.lock().0.as_ref().is_some_and(|k| k.failed)
    }

    /// Updates everything that reflects "OpenDictate is listening or working": the tray icon,
    /// and (macOS / Windows) grabbing Escape so it cancels instead of reaching the focused app.
    fn set_busy_ui(&self, busy: bool) {
        self.used.store(crate::history::now_ms(), Ordering::Relaxed);
        tray::set_dictation(&self.app, self.recording_id().is_some(), busy);
        #[cfg(target_os = "macos")]
        crate::macos::system::set_busy(busy);
        #[cfg(not(target_os = "linux"))]
        {
            let (escape_cancels, backend) = {
                let s = self.settings.read();
                (s.hotkeys.escape_cancels, s.hotkeys.backend)
            };
            let want = busy && escape_cancels && backend != crate::settings::HotkeyBackend::Disabled;
            if self.escape_grabbed.swap(want, Ordering::SeqCst) != want {
                let tx = self.tx.clone();
                crate::hotkeys::native_backend::set_escape(&self.app, want, move || {
                    let _ = tx.send(Input::Hotkey(HotkeyEvent::Escape));
                });
            }
        }
    }

    fn emit_status(&self, status: Status) {
        // While a newer recording is running, older sessions finish quietly.
        if let Some(rid) = self.recording_id() {
            if rid != status.session {
                return;
            }
        }
        overlay::update(&self.app, &status);
        let _ = self.app.emit("od://status", &status);
        *self.last_status.lock() = Some(status);
    }

    fn status(&self, phase: &'static str, mode: Mode, session: u64) -> Status {
        Status {
            phase,
            mode,
            message: None,
            preview: None,
            session,
            selection_chars: None,
            step: None,
            retryable: false,
            detail: None,
            about: "",
            act: None,
            hint: None,
            words: vec![],
            live: None,
        }
    }

    /// What there is to see while the user speaks.
    fn listening(&self, id: u64, mode: Mode) -> Status {
        let mut st = self.status("recording", mode, id);
        st.message = Some(if mode == Mode::Command { "Say what you want".into() } else { "Listening".into() });
        let done = self.history.stats();
        if done.dictations + done.commands < TOLD {
            let how = match &*self.phase.lock() {
                Phase::Recording(s) if s.id == id => s.slot.map(|slot| (slot, s.latched)),
                _ => None,
            };
            st.hint = how.map(|(slot, latched)| match latched {
                false => "Let go when you’re done".into(),
                true => {
                    let keys = &self.settings.read().hotkeys;
                    format!("Tap {} when you’re done", crate::hotkeys::say(if slot == Slot::Command { &keys.command } else { &keys.dictate }))
                }
            });
        }
        st
    }

    /// Shows a notice, once nothing else is going on.
    pub fn notify(self: &Arc<Self>, notice: Notice) {
        let engine = self.clone();
        tauri::async_runtime::spawn(async move {
            for _ in 0..200 {
                if !engine.busy() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
            let g = engine.settings.read().general.clone();
            if !g.show_overlay || !overlay::available() {
                crate::notify::send(notice.text, notice.detail.unwrap_or_default());
                return;
            }
            let id = engine.next_id.fetch_add(1, Ordering::Relaxed);
            let time = Duration::from_millis(match notice.act {
                Some(Act::RecordCall | Act::HearPlaying) => 12_000,
                _ if notice.error => 7000,
                Some(_) => 5000,
                None => 3500,
            });
            let mut st = engine.status("notice", Mode::Dictate, id);
            st.about = if notice.error { "error" } else if notice.recording { "recording" } else { "done" };
            st.message = Some(notice.text);
            st.detail = notice.detail;
            st.act = notice.act;
            engine.emit_status(st);
            overlay::show(&engine.app, g.overlay_position);
            engine.hide_later(id, time);
        });
    }

    /// While the user dictates into another app, a meeting that is being recorded doesn't listen.
    fn leave_out_of_meeting(&self, dictating: bool) {
        if let Some(m) = self.app.try_state::<Arc<Meetings>>() {
            m.dictating(dictating);
        }
    }

    /// Keeps music and videos out of what is being dictated. `listened`: somebody else did, before this recording.
    fn mind_what_plays(&self, settings: &Settings, mode: Mode, delayed: bool, listened: bool) {
        let what = settings.audio.playing;
        if what == Playing::Paused {
            tauri::async_runtime::spawn(crate::media::pause_playing());
        }
        let later = match what {
            // Once it is clear that somebody dictates, and the chime is over.
            Playing::Muted => CHIME_MS + if delayed { FEEDBACK_DELAY_MS } else { 0 } + if mode == Mode::Pending { settings.hotkeys.hold_threshold_ms } else { 0 },
            // Whatever plays before somebody listens to it can't be told from the user.
            _ => 0,
        };
        let app = self.app.clone();
        // In a call the others have to be heard, and in a meeting that is being recorded.
        let others = move || app.try_state::<Arc<Meetings>>().is_some_and(|m| m.recording()) || meetings::calls::in_call().unwrap_or(listened);
        *self.meanwhile.lock() = Meanwhile::begin(what, Duration::from_millis(later), others);
    }

    /// Everything can be heard again. Returns what was played.
    fn mind_no_more(&self) -> Option<Arc<Mutex<Played>>> {
        let played = self.meanwhile.lock().take().map(Meanwhile::end);
        tauri::async_runtime::spawn(crate::media::resume_paused());
        played
    }

    /// What was played while `captured` was recorded, which is `len` samples long at 16 kHz.
    pub fn played(&self, captured: &Captured, len: usize) -> Option<During> {
        let played = self.meanwhile.lock().as_ref()?.played();
        let played = played.lock();
        played.since(captured.began?, len)
    }

    /// OpenDictate ends.
    pub fn close(&self) {
        drop(self.meanwhile.lock().take().map(Meanwhile::end));
    }

    fn schedule(&self, session: u64, kind: TimerKind, after: Duration) {
        let tx = self.tx.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(after).await;
            let _ = tx.send(Input::Timer { session, kind });
        });
    }

    fn handle(self: &Arc<Self>, input: Input) {
        match input {
            Input::Hotkey(ev) => self.on_hotkey(ev),
            Input::Trigger(t) => self.on_trigger(t),
            Input::Timer { session, kind } => self.on_timer(session, kind),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Event handling
    // -----------------------------------------------------------------------------------------

    fn on_hotkey(self: &Arc<Self>, ev: HotkeyEvent) {
        log::debug!("hotkey event: {ev:?}");
        if self.paused.load(Ordering::Relaxed) {
            self.held.lock().clear();
            return;
        }
        // A key like Right ⌥ alone only counts when it is let go without having been part of
        // something else.
        let alone = |slot| self.modifier_only.read().get(&slot).copied().unwrap_or(false);
        match ev {
            HotkeyEvent::Pressed(Slot::Meeting) => {
                if self.held.lock().insert(Slot::Meeting) && !alone(Slot::Meeting) {
                    meetings::commands::toggle(&self.app, meetings::store::Kind::default());
                }
            }
            HotkeyEvent::Released(Slot::Meeting) => {
                if self.held.lock().remove(&Slot::Meeting) && alone(Slot::Meeting) {
                    meetings::commands::toggle(&self.app, meetings::store::Kind::default());
                }
            }
            HotkeyEvent::Pressed(slot) => {
                self.held.lock().insert(slot);
                self.on_press(slot);
            }
            HotkeyEvent::Released(slot) => {
                self.held.lock().remove(&slot);
                self.on_release(slot);
            }
            HotkeyEvent::Interrupted(slot) => {
                self.held.lock().remove(&slot);
                let cancel = matches!(&*self.phase.lock(), Phase::Recording(s) if s.slot == Some(slot) && s.key_down && !s.latched);
                if cancel {
                    self.cancel(false);
                }
            }
            HotkeyEvent::Escape => {
                if self.settings.read().hotkeys.escape_cancels && self.busy() {
                    self.cancel(true);
                }
            }
        }
    }

    fn on_press(self: &Arc<Self>, slot: Slot) {
        let command_enabled = self.settings.read().command.enabled;
        let action = {
            let mut phase = self.phase.lock();
            match &mut *phase {
                Phase::Idle => PressAction::Start,
                // Double-tap on the shared key: the second tap turns the dictation that the
                // first tap started into a voice command. Works with keys that can't be held
                // (e.g. the Copilot key, which only ever sends quick taps).
                Phase::Recording(s)
                    if command_enabled
                        && s.slot == Some(Slot::Shared)
                        && s.mode == Mode::Dictate
                        && s.latched
                        && s.started.elapsed() < Duration::from_millis(DOUBLE_TAP_MS) =>
                {
                    s.mode = Mode::Command;
                    s.feedback = true;
                    PressAction::SwitchToCommand(s.id)
                }
                Phase::Recording(s) if s.latched => PressAction::Stop,
                _ => PressAction::Ignore,
            }
        };
        match action {
            PressAction::Start => {
                let hk = self.settings.read().hotkeys.clone();
                let (mode, key_mode) = match slot {
                    Slot::Dictate => (Mode::Dictate, hk.dictate_mode),
                    Slot::Command => (Mode::Command, hk.command_mode),
                    Slot::Shared => (Mode::Pending, HotkeyMode::Hybrid),
                    Slot::Meeting => return,
                };
                let delay = self.modifier_only.read().get(&slot).copied().unwrap_or(false);
                self.start_recording(Some(slot), mode, key_mode, delay);
            }
            PressAction::Stop => self.stop_and_process(),
            PressAction::SwitchToCommand(id) => {
                log::info!("double tap: session {id} is now a voice command");
                self.sound(Sound::CommandStart);
                self.emit_status(self.listening(id, Mode::Command));
            }
            PressAction::Ignore => {}
        }
    }

    fn on_release(self: &Arc<Self>, slot: Slot) {
        let threshold = Duration::from_millis(self.settings.read().hotkeys.hold_threshold_ms);
        let mut stop = false;
        let mut goes_on = None;
        {
            let mut phase = self.phase.lock();
            if let Phase::Recording(s) = &mut *phase {
                if s.slot != Some(slot) || !s.key_down {
                    return;
                }
                s.key_down = false;
                let held = s.started.elapsed();
                match s.key_mode {
                    HotkeyMode::Toggle => s.latched = true,
                    HotkeyMode::Hold => stop = true,
                    HotkeyMode::Hybrid => {
                        if held >= threshold {
                            stop = true;
                        } else {
                            s.latched = true;
                            if s.mode == Mode::Pending {
                                s.mode = Mode::Dictate;
                            }
                            goes_on = Some((s.id, s.mode));
                        }
                    }
                }
                // A tap shorter than the feedback delay: show feedback now.
                if !stop && !s.feedback {
                    s.feedback = true;
                    let (id, mode) = (s.id, s.mode);
                    drop(phase);
                    self.show_recording_feedback(id, mode);
                    return;
                }
            }
        }
        if let Some((id, mode)) = goes_on {
            self.emit_status(self.listening(id, mode));
        }
        if stop {
            self.stop_and_process();
        }
    }

    fn on_trigger(self: &Arc<Self>, t: Trigger) {
        log::info!("trigger: {t:?}");
        match t {
            Trigger::ToggleDictate | Trigger::ToggleCommand => {
                if self.recording_id().is_some() {
                    self.stop_and_process();
                } else {
                    let mode = if matches!(t, Trigger::ToggleDictate) { Mode::Dictate } else { Mode::Command };
                    self.start_recording(None, mode, HotkeyMode::Toggle, false);
                }
            }
            Trigger::Stop => {
                if matches!(*self.phase.lock(), Phase::Recording(_)) {
                    self.stop_and_process();
                }
            }
            Trigger::Cancel => self.cancel(true),
            Trigger::QuickAction(id) => self.quick_action(id),
            Trigger::Retry => self.retry(),
        }
    }

    fn on_timer(self: &Arc<Self>, session: u64, kind: TimerKind) {
        match kind {
            TimerKind::Feedback => {
                let show = {
                    let mut p = self.phase.lock();
                    match &mut *p {
                        Phase::Recording(s) if s.id == session && !s.feedback => {
                            s.feedback = true;
                            Some(s.mode)
                        }
                        _ => None,
                    }
                };
                if let Some(mode) = show {
                    self.show_recording_feedback(session, mode);
                }
            }
            TimerKind::HoldThreshold => {
                let switched = {
                    let mut p = self.phase.lock();
                    match &mut *p {
                        Phase::Recording(s) if s.id == session && s.key_down && s.mode == Mode::Pending => {
                            s.mode = Mode::Command;
                            true
                        }
                        _ => false,
                    }
                };
                if switched {
                    self.sound(Sound::CommandStart);
                    self.emit_status(self.listening(session, Mode::Command));
                }
            }
            TimerKind::MaxDuration => {
                let same = matches!(&*self.phase.lock(), Phase::Recording(s) if s.id == session);
                if same {
                    log::info!("maximum recording length reached");
                    self.stop_and_process();
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Recording
    // -----------------------------------------------------------------------------------------

    fn start_recording(self: &Arc<Self>, slot: Option<Slot>, mode: Mode, key_mode: HotkeyMode, delay_feedback: bool) {
        let settings = self.settings.read().clone();
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        #[cfg(target_os = "macos")]
        crate::macos::system::set_busy(true);
        #[cfg(target_os = "macos")]
        if let Some(problem) = crate::audio::microphone_permission_problem() {
            self.fail(id, mode, problem);
            return;
        }
        let listened = settings.audio.playing == Playing::Muted && meetings::calls::somebody_listens();
        if let Err(e) = self.recorder.start(&settings.audio.input_device) {
            log::error!("microphone error: {e:#}");
            self.fail(id, mode, format!("Microphone error: {e:#}"));
            return;
        }
        self.mind_what_plays(&settings, mode, delay_feedback, listened);
        let session = Session {
            id,
            slot,
            mode,
            started: Instant::now(),
            key_down: slot.is_some(),
            latched: slot.is_none() || key_mode == HotkeyMode::Toggle,
            feedback: false,
            key_mode,
        };
        *self.phase.lock() = Phase::Recording(session);
        self.leave_out_of_meeting(true);
        #[cfg(target_os = "macos")]
        crate::macos::corrections::stop();
        log::info!("recording started (session {id}, {mode:?})");

        if delay_feedback {
            self.schedule(id, TimerKind::Feedback, Duration::from_millis(FEEDBACK_DELAY_MS));
        } else {
            if let Phase::Recording(s) = &mut *self.phase.lock() {
                s.feedback = true;
            }
            self.show_recording_feedback(id, mode);
        }
        if mode == Mode::Pending {
            self.schedule(id, TimerKind::HoldThreshold, Duration::from_millis(settings.hotkeys.hold_threshold_ms));
        }
        self.schedule(id, TimerKind::MaxDuration, Duration::from_secs(settings.audio.max_seconds.max(5) as u64));

        // Get everything ready while the user speaks: a connection, or a model on this computer.
        if let Ok(ep) = Endpoint::resolve(&settings.providers, &settings.dictation.stt.provider) {
            let http = self.llm.http.clone();
            let model = settings.dictation.stt.model.clone();
            tauri::async_runtime::spawn(async move {
                if ep.info.id == crate::local::PROVIDER {
                    return crate::local::warm_up(&model).await;
                }
                providers::warm_up(&http, &ep).await;
                meetings::stt::abilities(&http, &ep, &model).await;
            });
        }
        self.spawn_ear(id);
        self.spawn_reader(id, settings);
    }

    /// Shows the words while they are being said.
    fn spawn_reader(self: &Arc<Self>, id: u64, settings: Settings) {
        let Some(reader) = live::Reader::of(&settings).filter(|_| settings.general.show_overlay && overlay::available()) else { return };
        let engine = self.clone();
        tauri::async_runtime::spawn(async move {
            let goes_on = || engine.recording_id() == Some(id);
            let tell = |words: Vec<String>| {
                let mode = match &*engine.phase.lock() {
                    Phase::Recording(s) if s.id == id && s.feedback => s.mode,
                    _ => return,
                };
                let mut st = engine.listening(id, mode);
                st.live = Some(words);
                engine.emit_status(st);
            };
            let over = async {
                while goes_on() {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            };
            tokio::select! {
                () = live::read_along(engine.clone(), reader, settings, goes_on, tell) => {}
                // What the model is doing for this isn't wanted any more: now it is needed for the text.
                () = over => {}
            }
        });
    }

    fn show_recording_feedback(&self, id: u64, mode: Mode) {
        let settings = self.settings.read().clone();
        self.sound(if mode == Mode::Command { Sound::CommandStart } else { Sound::Start });
        self.emit_status(self.listening(id, mode));
        if settings.general.show_overlay {
            overlay::show(&self.app, settings.general.overlay_position);
        }
        self.set_busy_ui(true);
    }

    /// Tells the strip what is heard, as long as somebody dictates.
    fn spawn_ear(self: &Arc<Self>, id: u64) {
        let engine = self.clone();
        let mut heard = self.recorder.ear.count();
        // The light in the window follows the voice as well.
        let watched = self.app.get_webview_window(tray::MAIN_WINDOW).is_some_and(|w| w.is_visible().unwrap_or(false));
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(33)).await;
                let recording = matches!(&*engine.phase.lock(), Phase::Recording(s) if s.id == id);
                if !recording {
                    break;
                }
                let (n, steps) = engine.recorder.ear.since(heard);
                heard = n;
                overlay::hear(&engine.app, &steps);
                if watched {
                    let _ = engine.app.emit_to(tray::MAIN_WINDOW, "od://voice", engine.recorder.current_level());
                }
            }
        });
    }

    /// Cancels the recording if there is one, otherwise everything still being processed.
    fn cancel(self: &Arc<Self>, audible: bool) {
        let previous = std::mem::replace(&mut *self.phase.lock(), Phase::Idle);
        let (id, mode, had_feedback) = match previous {
            Phase::Recording(s) => {
                self.recorder.cancel();
                self.leave_out_of_meeting(false);
                self.mind_no_more();
                (s.id, s.mode, s.feedback)
            }
            Phase::Idle => {
                let tasks: Vec<(u64, tokio::task::AbortHandle)> = self.inflight.lock().drain().collect();
                let Some(last) = tasks.iter().map(|(id, _)| *id).max() else { return };
                for (_, abort) in tasks {
                    abort.abort();
                }
                (last, Mode::Dictate, true)
            }
        };
        log::info!("session {id} cancelled");
        // Otherwise its key was only part of another shortcut, and nobody has seen anything of it.
        if had_feedback {
            if audible {
                self.sound(Sound::Cancel);
            }
            let mut st = self.status("cancelled", mode, id);
            st.message = Some("Cancelled".into());
            self.emit_status(st);
            if audible {
                self.hide_later(id, Duration::from_millis(1200));
            } else {
                self.go_on();
            }
        }
        self.set_busy_ui(self.busy());
    }

    fn fail(self: &Arc<Self>, id: u64, mode: Mode, message: String) {
        self.sound(Sound::Error);
        {
            let g = self.settings.read().general.clone();
            if !g.show_overlay || !overlay::available() {
                crate::notify::send("OpenDictate".into(), message.clone());
            }
        }
        let mut st = self.status("error", mode, id);
        st.message = Some(message);
        st.retryable = self.kept.lock().0.as_ref().is_some_and(|k| k.id == id);
        st.act = st.retryable.then_some(Act::Retry);
        self.emit_status(st);
        let settings = self.settings.read().clone();
        if settings.general.show_overlay {
            overlay::show(&self.app, settings.general.overlay_position);
        }
        self.hide_later(id, Duration::from_millis(6000));
        self.set_busy_ui(self.busy());
    }

    fn hide_later(self: &Arc<Self>, id: u64, after: Duration) {
        let engine = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(after).await;
            loop {
                let last = engine.last_status.lock().as_ref().map(|s| (s.session, s.phase));
                if last.is_some_and(|(session, _)| session != id) {
                    return;
                }
                let over = !engine.busy() || matches!(last, Some((_, "cancelled")));
                if over && engine.recording_id().is_none() {
                    return engine.go_on();
                }
                // Somebody holds a key, maybe only for a shortcut.
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        });
    }

    /// The strip goes back to what was said before, if that is still on its way. Otherwise it goes.
    fn go_on(&self) {
        let before = self.inflight.lock().keys().copied().max();
        let Some(before) = before else { return overlay::hide(&self.app) };
        let mut st = self.status("processing", Mode::Dictate, before);
        st.step = Some("transcribing");
        self.emit_status(st);
    }

    fn stop_and_process(self: &Arc<Self>) {
        let session = {
            let mut p = self.phase.lock();
            match std::mem::replace(&mut *p, Phase::Idle) {
                Phase::Recording(s) => s,
                Phase::Idle => return,
            }
        };
        self.leave_out_of_meeting(false);
        let captured = self.recorder.stop();
        let played = self.mind_no_more();
        let captured = match captured {
            Ok(c) => c,
            Err(e) => {
                self.fail(session.id, session.mode, format!("Recording failed: {e:#}"));
                return;
            }
        };
        let mode = if session.mode == Mode::Pending { Mode::Dictate } else { session.mode };
        log::info!("recording stopped (session {}, {:.1}s, {:?})", session.id, captured.duration_secs(), mode);
        if !session.feedback {
            // Released before any feedback was shown: treat as an accidental tap.
            self.set_busy_ui(self.busy());
            return;
        }
        self.sound(Sound::Stop);
        let id = session.id;
        self.spawn_processing(id, mode, move |engine, turn| async move { engine.process(id, mode, captured, played, turn).await });
        #[cfg(target_os = "macos")]
        self.offer_to_hear_what_plays();
    }

    /// Runs a processing job in the background, holding a place in the insertion queue.
    fn spawn_processing<F, Fut>(self: &Arc<Self>, id: u64, mode: Mode, job: F)
    where
        F: FnOnce(Arc<Self>, Turn) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<Outcome>> + Send + 'static,
    {
        let turn = Turn { ticket: self.turns.take(), stile: self.turns.clone() };
        let engine = self.clone();
        let mut inflight = self.inflight.lock();
        let task = tauri::async_runtime::spawn(async move {
            let result = job(engine.clone(), turn).await;
            engine.finish(id, mode, result);
        });
        inflight.insert(id, task.inner().abort_handle());
        drop(inflight);
        self.set_busy_ui(true);
    }

    fn finish(self: &Arc<Self>, id: u64, mode: Mode, result: Result<Outcome>) {
        self.inflight.lock().remove(&id);
        self.set_busy_ui(self.busy());
        let recording = self.recording_id().is_some();
        match result {
            Ok(Outcome::Done { preview, copied_only, problem }) => {
                if !recording {
                    self.sound(Sound::Done);
                }
                let mut st = self.status("done", mode, id);
                st.preview = Some(preview);
                st.message = Some(if copied_only { "Copied to clipboard".into() } else { "Inserted".into() });
                self.emit_status(st);
                // The strip goes by itself, once the text has run through it.
                self.hide_later(id, overlay::LINGERS);
                if let Some(problem) = problem {
                    self.notify(Notice {
                        text: "Typed without cleaning it up".into(),
                        detail: Some(problem),
                        error: true,
                        act: Some(Act::Show("models".into())),
                        ..Default::default()
                    });
                }
            }
            Ok(Outcome::Nothing(reason)) => {
                let mut st = self.status("cancelled", mode, id);
                st.message = Some(reason);
                self.emit_status(st);
                self.hide_later(id, Duration::from_millis(1400));
            }
            Err(e) => {
                log::error!("session {id} failed: {e:#}");
                self.fail(id, mode, format!("{e:#}"));
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Processing pipeline
    // -----------------------------------------------------------------------------------------

    fn step(&self, id: u64, mode: Mode, step: &'static str, selection_chars: Option<usize>, words: Vec<Word>) {
        let mut st = self.status("processing", mode, id);
        st.step = Some(step);
        st.selection_chars = selection_chars;
        st.words = words;
        st.message = Some(
            match step {
                "transcribing" => "Writing it down",
                "thinking" => "Thinking",
                "polishing" => "Cleaning up",
                _ => "Typing",
            }
            .into(),
        );
        self.emit_status(st);
    }

    /// Waits (briefly) until the user has let go of the hotkey so injected shortcuts aren't
    /// combined with physically held modifiers.
    async fn wait_keys_released(&self) {
        for _ in 0..75 {
            if self.held.lock().is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Resamples, trims and encodes a recording, without what was `played` meanwhile. `None` when there is no speech in it.
    fn prepare_audio(settings: &Settings, captured: Captured, played: Option<Arc<Mutex<Played>>>) -> Result<Prepared> {
        let mut pcm = audio::resample_to_16k(&captured.samples, captured.sample_rate);
        // Digital silence (not just a quiet room) usually means a muted or wrong microphone.
        let peak = pcm.iter().fold(0f32, |m, v| m.max(v.abs()));
        let mut spoken = true;
        let mut heard = None;
        if let Some(played) = played.zip(captured.began).and_then(|(p, began)| p.lock().since(began, pcm.len())) {
            match playing::own(&pcm, &played, playing::threads()) {
                Some(own) => {
                    log::info!("something was playing, and is left out: {:.1} s of the user's own words", own.spoken);
                    spoken = own.spoken > playing::A_WORD;
                    heard = Some(std::mem::replace(&mut pcm, own.samples));
                }
                None => log::info!("something was playing, but the microphone didn't hear it"),
            }
        }
        // Also whether there is speech in it.
        let write = |pcm: &[f32]| -> Result<(Recording, bool)> {
            let analysis = audio::analyse(pcm);
            let slice = if analysis.has_speech && settings.audio.trim_silence { &pcm[analysis.start..analysis.end] } else { pcm };
            let secs = slice.len() as f32 / audio::TARGET_RATE as f32;
            Ok(((Arc::new(audio::encode_wav(slice, audio::TARGET_RATE)?), secs), analysis.has_speech))
        };
        let whole = heard.map(|h| write(&h)).transpose()?.map(|(whole, _)| whole);
        Ok(match write(&pcm)? {
            (own, true) if spoken => Prepared::Speech(own, whole),
            _ if pcm.len() > audio::TARGET_RATE as usize / 2 && peak < 0.0005 => Prepared::Muted,
            _ => Prepared::Silent(whole),
        })
    }

    /// Transcribes a prepared recording. On failure the audio is kept for [`Trigger::Retry`].
    async fn transcribe(&self, id: u64, settings: &Settings, wav: Arc<Vec<u8>>, secs: f32, mode: Mode) -> Result<String> {
        let d = &settings.dictation;
        let started = Instant::now();
        match self.write_down(settings, &d.stt, wav.as_ref().clone()).await {
            Ok(text) => {
                log::info!("transcribed {:.1}s of audio in {} ms", secs, started.elapsed().as_millis());
                self.kept.lock().written(id);
                Ok(text)
            }
            Err(e) => {
                self.kept.lock().keep(KeptJob { id, wav, secs, mode, failed: true });
                Err(e)
            }
        }
    }

    async fn write_down(&self, settings: &Settings, by: &ModelRef, wav: Vec<u8>) -> Result<String> {
        let ep = Endpoint::resolve(&settings.providers, &by.provider)?;
        let request = SttRequest { model: &by.model, wav, language: settings.language(false), terms: &settings.terms() };
        providers::transcribe(&self.llm.http, &ep, request).await
    }

    /// Tidies up what was said, the way it is written in `app`. Also returns the model that did it, and what went wrong.
    /// This is a refinement: if it's slow or fails, the text is what was said.
    async fn tidy_up(&self, settings: &Settings, text: &str, app: Option<&str>) -> (String, Option<String>, Option<String>) {
        let d = &settings.dictation;
        let budget = Duration::from_secs(6 + history::count_words(text) as u64 / 40);
        let prompt = settings.polish_prompt_in(app);
        let polish = self.ask(settings, &d.polish_model, d.polish_reasoning, &prompt, format!("<transcript>\n{text}\n</transcript>"), 0.0);
        match tokio::time::timeout(budget, polish).await {
            Ok(Ok(t)) if !t.trim().is_empty() => (t, Some(d.polish_model.model.clone()), None),
            Ok(Ok(_)) => (text.into(), None, None),
            Ok(Err(e)) => {
                log::warn!("formatting failed, inserting the raw transcript: {e:#}");
                (text.into(), None, Some(format!("{e:#}")))
            }
            Err(_) => {
                log::warn!("formatting took longer than {}s, inserting the raw transcript", budget.as_secs());
                (text.into(), None, Some(format!("{} took too long this time.", d.polish_model.model)))
            }
        }
    }

    /// Whether dictations are tidied up at the moment.
    fn tidies(&self, settings: &Settings) -> bool {
        let d = &settings.dictation;
        d.polish && !d.polish_model.is_nobody() && !(d.polish_model.provider == chatgpt::PROVIDER && self.llm.chatgpt.used_up())
    }

    /// Has the sound of an old dictation written down by another model. Both texts are kept, and the new one counts until
    /// somebody chooses.
    pub async fn write_again(&self, id: u64, by: ModelRef) -> Result<Entry> {
        let settings = self.settings.read().clone();
        let entry = self.history.get(id).ok_or_else(|| anyhow!("This dictation is no longer there."))?;
        let history = self.history.clone();
        let wav = tokio::task::spawn_blocking(move || history.sound(id)).await??;
        let raw = self.write_down(&settings, &by, wav).await?;
        if raw.trim().is_empty() {
            return Err(anyhow!("The model made out no words."));
        }
        let (text, llm_model, _) = if self.tidies(&settings) { self.tidy_up(&settings, &raw, entry.app.as_deref()).await } else { (raw.clone(), None, None) };
        let text = apply_replacements(text.trim(), &settings.dictation.replacements);
        let new = Version { provider: by.provider, model: by.model, text, transcript: raw };
        self.history
            .change(id, |e| {
                if e.versions.is_empty() {
                    let provider = if e.stt_provider.is_empty() { settings.dictation.stt.provider.clone() } else { e.stt_provider.clone() };
                    e.versions.push(Version { provider, model: e.stt_model.clone(), text: e.text.clone(), transcript: e.transcript.clone() });
                }
                // Once more by the same one replaces what it made of it before, but never what was typed.
                match e.versions.iter().skip(1).position(|v| (&v.provider, &v.model) == (&new.provider, &new.model)) {
                    Some(at) => e.versions[at + 1] = new.clone(),
                    None => e.versions.push(new.clone()),
                }
                choose(e, &new);
                if llm_model.is_some() {
                    e.llm_model = llm_model;
                }
            })
            .ok_or_else(|| anyhow!("This dictation is no longer there."))
    }

    /// Which of the texts of a dictation counts.
    pub fn choose_version(&self, id: u64, index: usize) -> Option<Entry> {
        self.history.change(id, |e| {
            if let Some(v) = e.versions.get(index).cloned() {
                choose(e, &v);
            }
        })
    }

    /// Something plays that could be kept out of the text, but macOS has to be asked. Said once, after the dictation.
    #[cfg(target_os = "macos")]
    fn offer_to_hear_what_plays(self: &Arc<Self>) {
        {
            let s = self.settings.read();
            // Without the strip there is nothing to click on.
            if s.audio.playing != Playing::LeftOut || s.audio.playing_offered || !s.general.show_overlay {
                return;
            }
        }
        let engine = self.clone();
        std::thread::spawn(move || {
            if !playing::could_help() {
                return;
            }
            if let Err(e) = crate::commands::change_settings(&engine.app, |s| s.audio.playing_offered = true) {
                log::warn!("it could not be remembered that this was said: {e:#}");
            }
            engine.notify(Notice {
                text: "Keep videos out of your text?".into(),
                detail: Some("macOS asks you to allow it.".into()),
                act: Some(Act::HearPlaying),
                ..Default::default()
            });
        });
    }

    /// Has macOS ask whether OpenDictate may hear what is played.
    #[cfg(target_os = "macos")]
    pub fn ask_to_hear_what_plays(self: &Arc<Self>) {
        let engine = self.clone();
        crate::macos::system_audio::request_permission(move |allowed| {
            if allowed {
                engine.notify(Notice { text: "Videos stay out of your text now".into(), ..Default::default() });
            }
        });
    }

    /// Somebody has put a word right that was typed for them: it is remembered, and they are told.
    #[cfg(target_os = "macos")]
    fn learned(self: &Arc<Self>, was: String, word: String) {
        // Names, and no ordinary words: those are right somewhere else.
        if !word.chars().any(char::is_uppercase) || self.settings.read().terms().contains(&word) {
            return;
        }
        if let Err(e) = crate::commands::change_settings(&self.app, |s| s.learn(&word, &was)) {
            log::warn!("a name could not be remembered: {e:#}");
        }
        self.notify(Notice {
            text: format!("Learned “{word}”"),
            detail: Some("It is spelled right from now on.".into()),
            act: Some(Act::Unlearn(word)),
            ..Default::default()
        });
    }

    async fn ask(&self, settings: &Settings, model: &ModelRef, reasoning: Reasoning, system: &str, user: String, temperature: f32) -> Result<String> {
        let options = ChatOptions {
            temperature: Some(temperature),
            reasoning,
            schema: None,
            timeout: Duration::from_secs(90),
        };
        self.llm.ask(&settings.providers, model, &[msg("system", system), msg("user", user)], &options).await
    }

    /// Types `text` into the focused app. Returns (copied_only, app id).
    async fn insert(&self, id: u64, text: &str, settings: &Settings, turn: &Turn) -> Result<(bool, Option<String>)> {
        turn.wait().await;
        let _io = self.io_lock.lock().await;
        self.wait_keys_released().await;
        let app = active_app::active_app().await;
        let terminal = app.as_deref().map(active_app::is_terminal).unwrap_or(false);
        log::debug!("inserting into {app:?} (terminal: {terminal})");
        let output = self.output.clone();
        let cfg = settings.output.clone();
        #[cfg(target_os = "macos")]
        if settings.general.show_overlay && cfg.method != crate::settings::OutputMethod::Clipboard {
            crate::macos::overlay::lands(id, text);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = id;
        let text = text.to_string();
        let outcome = tokio::task::spawn_blocking(move || output.insert(&text, &cfg, terminal)).await??;
        Ok((outcome == InsertOutcome::CopiedOnly, app))
    }

    async fn capture_selection(&self, method: SelectionMethod) -> Option<String> {
        if method == SelectionMethod::None {
            return None;
        }
        let _io = self.io_lock.lock().await;
        self.wait_keys_released().await;
        let terminal = match method {
            SelectionMethod::Copy => active_app::active_app().await.as_deref().map(active_app::is_terminal).unwrap_or(false),
            _ => false,
        };
        let output = self.output.clone();
        tokio::task::spawn_blocking(move || output.capture_selection(method, terminal).0).await.ok().flatten()
    }

    async fn process(self: Arc<Self>, id: u64, mode: Mode, captured: Captured, played: Option<Arc<Mutex<Played>>>, turn: Turn) -> Result<Outcome> {
        let settings = self.settings.read().clone();
        // It takes a moment to tell the user from what was playing.
        let takes = played.as_ref().is_some_and(|p| p.lock().any());
        if takes {
            self.step(id, mode, "transcribing", None, vec![]);
        }
        let prepared = tokio::task::spawn_blocking(move || Self::prepare_audio(&settings, captured, played)).await??;
        let (outcome, whole) = match prepared {
            Prepared::Speech((wav, secs), whole) => {
                if !takes {
                    self.step(id, mode, "transcribing", None, vec![]);
                }
                (self.clone().process_wav(id, mode, wav, secs, turn).await?, whole)
            }
            Prepared::Silent(whole) => (Outcome::Nothing("No speech detected".into()), whole),
            Prepared::Muted => {
                return Err(anyhow!("No sound from the microphone. Is it muted, or is another one chosen in OpenDictate?"))
            }
        };
        if let (Outcome::Nothing(_), Some((wav, secs))) = (&outcome, whole) {
            log::info!("nothing but what was playing: the whole recording can be written down from the menu");
            self.kept.lock().keep(KeptJob { id, wav, secs, mode, failed: false });
        }
        Ok(outcome)
    }

    async fn process_wav(self: Arc<Self>, id: u64, mode: Mode, wav: Arc<Vec<u8>>, secs: f32, turn: Turn) -> Result<Outcome> {
        let started = Instant::now();
        let settings = self.settings.read().clone();

        if mode == Mode::Command {
            // Read the selection while the transcription is in flight.
            let selection_fut = self.capture_selection(settings.command.selection_method);
            let transcript_fut = self.transcribe(id, &settings, wav, secs, mode);
            let (selection, transcript) = tokio::join!(selection_fut, transcript_fut);
            return self.run_command(id, &settings, transcript?, selection, secs, started, &turn).await;
        }

        // Dictation.
        let tidies = self.tidies(&settings);
        // Where it goes says how it is written.
        let place = async {
            if tidies && settings.dictation.tones.iter().any(|t| t.tone != Tone::Natural) { active_app::active_app().await } else { None }
        };
        let (raw, place) = tokio::join!(self.transcribe(id, &settings, wav.clone(), secs, mode), place);
        let raw = raw?;
        if settings.command.enabled {
            if let Some(instruction) = strip_trigger_word(&raw, &settings.command.trigger_word) {
                // "Jarvis, make this formal": the dictation turns into a command.
                self.step(id, Mode::Command, "thinking", None, words::said(&instruction));
                let selection = self.capture_selection(settings.command.selection_method).await;
                return self.run_command(id, &settings, instruction, selection, secs, started, &turn).await;
            }
        }
        let d = &settings.dictation;
        let mut text = raw.clone();
        let mut llm_model = None;
        let mut problem = None;
        if tidies && !text.trim().is_empty() {
            self.step(id, mode, "polishing", None, words::said(&raw));
            (text, llm_model, problem) = self.tidy_up(&settings, &raw, place.as_deref()).await;
            if llm_model.is_some() {
                self.unpolished.store(false, Ordering::Relaxed);
            }
        }
        // Said once, not after every sentence.
        let problem = problem.filter(|_| !self.unpolished.swap(true, Ordering::Relaxed));
        let mut text = apply_replacements(text.trim(), &d.replacements);
        if text.is_empty() || is_hallucination(&text, secs) {
            return Ok(Outcome::Nothing("No speech detected".into()));
        }
        if d.trailing_space && !text.ends_with(char::is_whitespace) {
            text.push(' ');
        }
        self.step(id, mode, "inserting", None, words::typed(&raw, &text));
        let (copied_only, app) = self.insert(id, &text, &settings, &turn).await?;
        #[cfg(target_os = "macos")]
        if d.learns && !copied_only {
            let engine = self.clone();
            crate::macos::corrections::watch(text.trim_end().to_string(), move |was, now| engine.learned(was, now));
        }
        let days = d.keep_sound_days;
        let entry = Entry {
            kind: "dictation".into(),
            text: text.trim_end().to_string(),
            transcript: raw,
            audio_secs: secs,
            latency_ms: started.elapsed().as_millis() as u64,
            stt_model: d.stt.model.clone(),
            stt_provider: d.stt.provider.clone(),
            llm_model,
            inserted: !copied_only,
            app,
            ..Default::default()
        };
        self.record(entry, (days > 0).then(|| wav.as_slice()));
        Ok(Outcome::Done { preview: preview(&text), copied_only, problem })
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_command(
        &self,
        id: u64,
        settings: &Settings,
        instruction: String,
        selection: Option<String>,
        secs: f32,
        started: Instant,
        turn: &Turn,
    ) -> Result<Outcome> {
        let mode = Mode::Command;
        if instruction.trim().is_empty() {
            return Ok(Outcome::Nothing("No speech detected".into()));
        }
        self.step(id, mode, "thinking", Some(selection.as_ref().map_or(0, |s| s.chars().count())), words::said(&instruction));
        let c = &settings.command;
        let (system, user) = match &selection {
            Some(sel) => (
                settings.selection_prompt().to_string(),
                format!("<instruction>\n{instruction}\n</instruction>\n\n<selected_text>\n{sel}\n</selected_text>"),
            ),
            None => (settings.generate_prompt().to_string(), instruction.clone()),
        };
        let result = self.ask(settings, &c.llm, c.reasoning, &system, user, c.temperature).await?;
        if result.trim().is_empty() {
            return Err(anyhow!("The model returned an empty answer."));
        }
        self.step(id, mode, "inserting", None, words::said(&instruction));
        let (copied_only, app) = self.insert(id, &result, settings, turn).await?;
        self.record(Entry {
            kind: "command".into(),
            text: result.clone(),
            transcript: instruction,
            selection: selection.map(|s| s.chars().take(2000).collect()),
            audio_secs: secs,
            latency_ms: started.elapsed().as_millis() as u64,
            stt_model: settings.dictation.stt.model.clone(),
            llm_model: Some(c.llm.model.clone()),
            inserted: !copied_only,
            app,
            ..Default::default()
        }, None);
        Ok(Outcome::Done { preview: preview(&result), copied_only, problem: None })
    }

    /// Puts it into the list, with its sound if that is to be kept.
    fn record(&self, entry: Entry, wav: Option<&[u8]>) {
        let g = self.settings.read().general.clone();
        let wav = wav.filter(|_| g.history_enabled);
        let mut saved = self.history.add(Entry { sound: wav.is_some(), ..entry }, g.history_enabled, g.history_limit);
        if let Some(Err(e)) = wav.map(|wav| self.history.keep_sound(saved.id, wav)) {
            log::warn!("the sound of a dictation could not be kept: {e:#}");
            saved = self.history.change(saved.id, |e| e.sound = false).unwrap_or(saved);
        }
        let _ = self.app.emit("od://history", &saved);
    }

    /// Re-runs the last recording that was kept.
    fn retry(self: &Arc<Self>) {
        let Some(job) = self.kept.lock().0.take() else {
            log::info!("nothing to retry");
            return;
        };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        log::info!("retrying a {:.1}s recording as session {id}", job.secs);
        let settings = self.settings.read().clone();
        if settings.general.show_overlay && self.recording_id().is_none() {
            overlay::show(&self.app, settings.general.overlay_position);
        }
        let KeptJob { wav, secs, mode, .. } = job;
        self.spawn_processing(id, mode, move |engine, turn| async move {
            engine.step(id, mode, "transcribing", None, vec![]);
            engine.process_wav(id, mode, wav, secs, turn).await
        });
    }

    /// Applies a saved prompt to the selected text without speaking.
    fn quick_action(self: &Arc<Self>, action_id: String) {
        let settings = self.settings.read().clone();
        let Some(action) = settings.command.quick_actions.iter().find(|a| a.id == action_id).cloned() else {
            log::warn!("unknown quick action '{action_id}'");
            return;
        };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.spawn_processing(id, Mode::Action, move |engine, turn| async move {
            let started = Instant::now();
            let mut st = engine.status("processing", Mode::Action, id);
            st.message = Some(action.name.clone());
            st.step = Some("thinking");
            st.words = words::said(&action.name);
            engine.emit_status(st);
            if settings.general.show_overlay && engine.recording_id().is_none() {
                overlay::show(&engine.app, settings.general.overlay_position);
            }
            let method = match settings.command.selection_method {
                SelectionMethod::None => SelectionMethod::Copy,
                m => m,
            };
            let Some(selection) = engine.capture_selection(method).await else {
                return Err(anyhow!("Select some text first, then run “{}”.", action.name));
            };
            let c = &settings.command;
            let user = format!("<instruction>\n{}\n</instruction>\n\n<selected_text>\n{selection}\n</selected_text>", action.prompt);
            let result = engine.ask(&settings, &c.llm, c.reasoning, settings.selection_prompt(), user, c.temperature).await?;
            if result.trim().is_empty() {
                return Err(anyhow!("The model returned an empty answer."));
            }
            engine.step(id, Mode::Action, "inserting", None, words::said(&action.name));
            let (copied_only, app) = engine.insert(id, &result, &settings, &turn).await?;
            engine.record(Entry {
                kind: "action".into(),
                text: result.clone(),
                transcript: action.name.clone(),
                selection: Some(selection.chars().take(2000).collect()),
                latency_ms: started.elapsed().as_millis() as u64,
                llm_model: Some(c.llm.model.clone()),
                inserted: !copied_only,
                app,
                ..Default::default()
            }, None);
            Ok(Outcome::Done { preview: preview(&result), copied_only, problem: None })
        });
    }
}

enum PressAction {
    Start,
    Stop,
    SwitchToCommand(u64),
    Ignore,
}

pub enum Outcome {
    /// `problem`: what went wrong on the way, though the text was inserted.
    Done { preview: String, copied_only: bool, problem: Option<String> },
    Nothing(String),
}

fn preview(text: &str) -> String {
    let t = text.trim();
    let mut p: String = t.chars().take(140).collect();
    if t.chars().count() > 140 {
        p.push('…');
    }
    p
}

fn choose(e: &mut Entry, v: &Version) {
    (e.text, e.transcript) = (v.text.clone(), v.transcript.clone());
    (e.stt_provider, e.stt_model) = (v.provider.clone(), v.model.clone());
}

pub fn apply_replacements(text: &str, replacements: &[crate::settings::Replacement]) -> String {
    let mut out = text.to_string();
    for r in replacements {
        if r.from.trim().is_empty() {
            continue;
        }
        out = replace_case_insensitive(&out, r.from.trim(), &r.to);
    }
    out
}

fn replace_case_insensitive(haystack: &str, needle: &str, with: &str) -> String {
    let lower_h = haystack.to_lowercase();
    let lower_n = needle.to_lowercase();
    if lower_h.len() != haystack.len() || lower_n.is_empty() {
        // Lowercasing changed byte lengths (rare scripts): fall back to exact matching.
        return haystack.replace(needle, with);
    }
    let mut out = String::with_capacity(haystack.len());
    let mut i = 0;
    while let Some(pos) = lower_h[i..].find(&lower_n) {
        let start = i + pos;
        let end = start + lower_n.len();
        let boundary_ok = haystack[..start].chars().last().map(|c| !c.is_alphanumeric()).unwrap_or(true)
            && haystack[end..].chars().next().map(|c| !c.is_alphanumeric()).unwrap_or(true);
        out.push_str(&haystack[i..start]);
        out.push_str(if boundary_ok { with } else { &haystack[start..end] });
        i = end;
    }
    out.push_str(&haystack[i..]);
    out
}

/// If `text` starts with the command word (case-insensitive, ignoring punctuation), returns
/// the rest of the sentence: the instruction.
pub fn strip_trigger_word(text: &str, word: &str) -> Option<String> {
    let word = word.trim();
    if word.is_empty() {
        return None;
    }
    let normalize = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let target = normalize(word);
    if target.is_empty() {
        return None;
    }
    // Walk the leading words of the transcript until they spell the trigger word.
    let mut acc = String::new();
    for (idx, ch) in text.char_indices() {
        if ch.is_alphanumeric() {
            acc.extend(ch.to_lowercase());
            if acc == target {
                let rest = &text[idx + ch.len_utf8()..];
                // Must end at a word boundary.
                if rest.chars().next().map(|c| c.is_alphanumeric()).unwrap_or(false) {
                    return None;
                }
                let rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
                return if rest.is_empty() { None } else { Some(rest.to_string()) };
            }
            if !target.starts_with(&acc) {
                return None;
            }
        }
    }
    None
}

/// Whisper-style models invent these on near-silent audio.
pub fn is_hallucination(text: &str, secs: f32) -> bool {
    if secs > 3.0 {
        return false;
    }
    let t: String = text.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect();
    matches!(t.trim(), "thank you" | "you" | "bye") || is_credit(text)
}

/// The last words of videos, with which Whisper-style models fill silence: they have learned from
/// subtitles.
pub fn is_credit(text: &str) -> bool {
    let t: String = text.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect();
    let t = t.trim();
    const WHOLE: &[&str] = &[
        "thanks for watching",
        "thank you for watching",
        "abone olmayı unutmayın",
        "izlediğiniz için teşekkürler",
        "izlediğiniz için teşekkür ederim",
        "vielen dank fürs zuschauen",
        "gracias por ver el video",
        "merci davoir regardé cette vidéo",
        "grazie per aver guardato il video",
        "obrigado por assistir",
        "продолжение следует",
        "спасибо за просмотр",
        "ご視聴ありがとうございました",
        "ご清聴ありがとうございました",
        "시청해주셔서 감사합니다",
        "시청해 주셔서 감사합니다",
        "谢谢观看",
        "感谢观看",
    ];
    const PART: &[&str] = &["amaraorg", "altyazı mk", "untertitelung des zdf", "untertitel im auftrag des zdf", "субтитры сделал", "субтитры создавал", "请不吝点赞"];
    WHOLE.contains(&t) || PART.iter().any(|p| t.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        meetings::{
            echo::tests::room,
            speech::tests::{hiss, voice},
        },
        playing::tests::{mix, video},
        settings::Replacement,
    };

    #[test]
    fn what_could_not_be_written_down_is_not_forgotten() {
        let job = |id, failed| KeptJob { id, wav: Arc::default(), secs: 1.0, mode: Mode::Dictate, failed };
        let mut kept = Kept::default();
        let mut after = |what: &dyn Fn(&mut Kept)| {
            what(&mut kept);
            kept.0.as_ref().map(|k| k.id)
        };
        assert_eq!(after(&|k| k.keep(job(1, true))), Some(1));
        // Maybe a word, maybe only the video.
        assert_eq!(after(&|k| k.keep(job(2, false))), Some(1));
        assert_eq!(after(&|k| k.keep(job(4, true))), Some(4));
        // An older one took longer.
        assert_eq!(after(&|k| k.keep(job(3, true))), Some(4));
        assert_eq!(after(&|k| k.written(3)), Some(4));
        assert_eq!(after(&|k| k.written(5)), None);
        assert_eq!(after(&|k| k.keep(job(7, false))), Some(7));
        assert_eq!(after(&|k| k.keep(job(6, false))), Some(7));
        assert_eq!(after(&|k| k.keep(job(6, true))), Some(6));
    }

    #[test]
    fn the_whole_recording_stays_when_something_was_playing() {
        const RATE: usize = audio::TARGET_RATE as usize;
        let (secs, began) = (6.0, Instant::now());
        let heard = room(&video(secs), 0.5, 0.04);
        let mut user = vec![0f32; heard.len()];
        user[RATE * 2..RATE * 4].copy_from_slice(&voice(2.0, 0.2, 110.0));
        let prepared = |mic: Vec<f32>, plays: bool| {
            let played = plays.then(|| Arc::new(Mutex::new(Played::all(video(secs), began))));
            Engine::prepare_audio(&Settings::default(), Captured { samples: mic, sample_rate: RATE as u32, began: Some(began) }, played).unwrap()
        };
        let noise = hiss(secs, 0.0008);
        assert!(matches!(prepared(mix(&[&heard, &noise]), true), Prepared::Silent(Some((_, whole))) if whole > 4.0));
        assert!(matches!(prepared(mix(&[&heard, &user, &noise]), true), Prepared::Speech((_, own), Some((_, whole))) if own < whole));
        assert!(matches!(prepared(mix(&[&user, &noise]), false), Prepared::Speech(_, None)));
        assert!(matches!(prepared(noise, false), Prepared::Silent(None)));
    }

    #[test]
    fn replacements_respect_word_boundaries() {
        let r = vec![Replacement { from: "open dictate".into(), to: "OpenDictate".into() }];
        assert_eq!(apply_replacements("I love Open Dictate a lot", &r), "I love OpenDictate a lot");
        let r = vec![Replacement { from: "cat".into(), to: "dog".into() }];
        assert_eq!(apply_replacements("concatenate the cat", &r), "concatenate the dog");
    }

    #[tokio::test]
    async fn turnstile_orders_insertions() {
        let stile = Arc::new(Turnstile::default());
        let t0 = Turn { ticket: stile.take(), stile: stile.clone() };
        let t1 = Turn { ticket: stile.take(), stile: stile.clone() };
        let t2 = Turn { ticket: stile.take(), stile: stile.clone() };
        // Ticket 1 is abandoned early (e.g. no speech): it must not block ticket 2.
        drop(t1);
        let order = Arc::new(Mutex::new(Vec::new()));
        let o2 = order.clone();
        let h2 = tokio::spawn(async move {
            t2.wait().await;
            o2.lock().push(2);
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(order.lock().is_empty(), "ticket 2 must wait for ticket 0");
        t0.wait().await;
        order.lock().push(0);
        drop(t0);
        h2.await.unwrap();
        assert_eq!(*order.lock(), vec![0, 2]);
    }

    #[test]
    fn trigger_word() {
        assert_eq!(strip_trigger_word("Jarvis, make this formal.", "jarvis").as_deref(), Some("make this formal."));
        assert_eq!(strip_trigger_word("Hey Jarvis translate to German", "Hey Jarvis").as_deref(), Some("translate to German"));
        assert_eq!(strip_trigger_word("Jarvisification is a word", "jarvis"), None);
        assert_eq!(strip_trigger_word("I told Jarvis hello", "jarvis"), None);
        assert_eq!(strip_trigger_word("anything", ""), None);
        assert_eq!(strip_trigger_word("Komut: bunu resmi yap", "komut").as_deref(), Some("bunu resmi yap"));
    }

    #[test]
    fn hallucinations() {
        assert!(is_hallucination("Thank you.", 1.0));
        assert!(!is_hallucination("Thank you.", 5.0));
        assert!(!is_hallucination("Thank you for the report", 1.0));
    }
}

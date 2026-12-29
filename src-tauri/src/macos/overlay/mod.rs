//! The strip shown at the edge of the screen while listening and working. (On Linux and Windows
//! it is a small web view: `src/overlay.tsx`.)
//!
//! It is a borderless, non-activating panel: it can never take keyboard focus (so pasted text
//! always lands in the app you are typing in), it floats above full-screen apps and on every
//! Space, survives "Hide OpenDictate" (⌘H), and costs no web view. The mouse goes through it,
//! unless there is something to click.
//!
//! One light does everything in it. It listens as a moon, its lines swing with the voice, close to
//! the words that were said, and run through the moon to where the text was typed: `story` plays
//! what happens in the right order, `voice` moves the light, `light` draws it with Metal, `text`
//! is what there is to read beside it, `live` the words while somebody still speaks, and `flight` leaves the strip. Nobody waits for any of
//! this: the text is typed as soon as it is there.

mod flight;
mod light;
mod live;
#[cfg(debug_assertions)]
pub mod photos;
mod story;
mod text;
mod voice;

use std::{
    cell::RefCell,
    collections::VecDeque,
    ptr::NonNull,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use block2::RcBlock;
use objc2::{define_class, msg_send, rc::Retained, runtime::AnyObject, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityAnnouncementKey, NSAccessibilityAnnouncementRequestedNotification, NSAccessibilityButtonRole,
    NSAccessibilityPostNotificationWithUserInfo, NSAccessibilityPriorityKey, NSAccessibilityPriorityLevel, NSAccessibilityStaticTextRole,
    NSApplication, NSBackingStoreType, NSColor, NSEvent, NSFont, NSPanel, NSScreen, NSStatusWindowLevel, NSView, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CGAffineTransform, CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSDictionary, NSNumber, NSObjectProtocol, NSRunLoop, NSRunLoopCommonModes, NSString, NSTimer};
use objc2_quartz_core::{CADisplayLink, CALayer, CATransaction};
use parking_lot::Mutex;

use self::{
    flight::{Flight, Rect},
    light::{Canvas, Light},
    live::{Live, Pen, Place},
    story::{Cue, Note, Story},
    text::Look,
    voice::{Doing, Mood, Scene, H, NOTE, R},
};
use super::caret;
use crate::{
    ear::{Ear, Heard, PACE},
    engine::{Act, Status},
    settings::OverlayPosition,
};

/// How wide the strip can be, and how high if there is a lot to read.
const MAX: CGFloat = 560.0;
const TALL: CGFloat = 112.0;
/// Room around it for its shadow, which falls down.
const SIDE: CGFloat = 64.0;
const ABOVE: CGFloat = 44.0;
const BELOW: CGFloat = 80.0;
const PANEL: CGSize = CGSize { width: MAX + SIDE * 2.0, height: BELOW + TALL + ABOVE };
/// Distance between the strip and the Dock / menu bar.
const EDGE_MARGIN: CGFloat = 26.0;
/// From the left end to the time, and to what there is to read beside the moon.
const INSET: CGFloat = 20.0;
const TEXT: CGFloat = 55.0;
/// Between what stands side by side, and after the last of it.
const GAP: CGFloat = 14.0;
const AFTER: CGFloat = 24.0;
/// The time takes that much from the voice.
const TIME: f32 = 34.0;
const BUTTON_H: CGFloat = 32.0;
/// Seconds without a word until it is told how to end it, and until whoever has not said a word yet is
/// told.
const PAUSE: f32 = 0.8;
const SHY: f32 = 4.0;
/// The threads that fly: those in front, by day and by night, and those behind. On white paper the
/// light has to be blue, and most web pages are white by night too.
const DAY: [f32; 3] = [0.118, 0.384, 0.839];
const NIGHT: [f32; 3] = [0.96, 0.97, 1.0];
const FAR: [f32; 3] = [0.298, 0.545, 0.957];

fn rect(x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

fn holds(r: &CGRect, p: CGPoint) -> bool {
    p.x >= r.origin.x && p.x <= r.origin.x + r.size.width && p.y >= r.origin.y && p.y <= r.origin.y + r.size.height
}

fn grey(white: u8, alpha: CGFloat) -> Retained<NSColor> {
    let w = CGFloat::from(white) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(w, w, w, alpha)
}

/// "0:07"
fn length(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// What everything is written with.
struct Type {
    title: Retained<NSFont>,
    says: Retained<NSFont>,
    live: Retained<NSFont>,
    small: Retained<NSFont>,
    digits: Retained<NSFont>,
    cancel: Retained<NSFont>,
    key: Retained<NSFont>,
    task: Retained<NSFont>,
}

impl Type {
    fn new() -> Self {
        // Between regular and medium: light on dark looks heavier than it is, and small.
        let plain = |size| NSFont::systemFontOfSize_weight(size, 0.11);
        Self {
            title: NSFont::systemFontOfSize_weight(13.5, 0.27),
            says: plain(13.5),
            live: plain(14.0),
            small: plain(12.0),
            digits: NSFont::monospacedDigitSystemFontOfSize_weight(12.5, 0.11),
            cancel: plain(13.0),
            key: plain(11.0),
            task: NSFont::systemFontOfSize_weight(12.5, 0.25),
        }
    }
}

fn group(on: &CALayer) -> Retained<CALayer> {
    let l = CALayer::layer();
    on.addSublayer(&l);
    l
}

/// Some text on the glass.
struct Line {
    layer: Retained<CALayer>,
    size: CGSize,
    text: String,
    scale: CGFloat,
    /// How much of it is seen.
    seen: f32,
}

impl Line {
    fn new(on: &CALayer) -> Self {
        let layer = group(on);
        layer.setOpacity(0.0);
        Self { layer, size: CGSize::ZERO, text: String::new(), scale: 0.0, seen: 0.0 }
    }

    /// Text that is there as soon as what it is on is there.
    fn fixed(on: &CALayer, text: &str, look: &Look, scale: CGFloat) -> Self {
        let mut line = Self::new(on);
        line.write(text, look, scale);
        line.seen = 1.0;
        line.layer.setOpacity(1.0);
        line
    }

    fn write(&mut self, text: &str, look: &Look, scale: CGFloat) {
        if self.text == text && self.scale == scale {
            return;
        }
        (self.text, self.scale) = (text.into(), scale);
        let made = text::picture(text, look, scale);
        self.size = made.as_ref().map_or(CGSize::ZERO, |(_, size)| *size);
        self.layer.setContentsScale(scale);
        // SAFETY: an image is what a layer shows.
        unsafe { self.layer.setContents(made.as_ref().map(|(image, _)| (**image).as_ref())) };
    }

    fn put(&self, x: CGFloat, y: CGFloat) {
        self.layer.setFrame(CGRect::new(CGPoint::new(x, y), self.size));
    }

    fn fade(&mut self, shown: bool, dt: f32) {
        self.seen = fades(self.seen, shown, dt);
        self.layer.setOpacity(self.seen);
    }
}

/// What goes makes way for what comes.
fn fades(seen: f32, shown: bool, dt: f32) -> f32 {
    if shown { (seen + dt / 0.2).min(1.0) } else { (seen - dt / 0.1).max(0.0) }
}

struct Button {
    ground: Retained<CALayer>,
    label: Line,
    /// Where it begins, and how wide it is.
    at: CGFloat,
    wide: CGFloat,
    /// The mouse is on it.
    lit: f32,
    /// It is only text until then.
    quiet: bool,
}

impl Button {
    fn new(on: &CALayer, label: &str, quiet: bool, at: CGFloat, look: &Look, scale: CGFloat) -> Self {
        let ground = group(on);
        ground.setCornerRadius(BUTTON_H / 2.0);
        let label = Line::fixed(&ground, label, look, scale);
        let room = if quiet { 11.0 } else { 14.0 };
        let wide = (label.size.width + room * 2.0).round();
        label.put(room, (BUTTON_H - label.size.height) / 2.0);
        Self { ground, label, at, wide, lit: 0.0, quiet }
    }

    fn draw(&mut self, mid: CGFloat, over: bool, dt: f32) {
        self.lit = fades(self.lit, over, dt);
        let (from, to) = if self.quiet { (0.0, 0.1) } else { (0.15, 0.23) };
        self.ground.setBackgroundColor(Some(&grey(255, from + (to - from) * CGFloat::from(self.lit)).CGColor()));
        self.ground.setFrame(rect(self.at, mid - BUTTON_H / 2.0, self.wide, BUTTON_H));
        self.label.layer.setOpacity(if self.quiet { 0.72 + 0.28 * self.lit } else { 1.0 });
    }

    fn holds(&self, x: CGFloat) -> bool {
        x >= self.at && x <= self.at + self.wide
    }
}

/// What there is to read beside the moon.
struct Told {
    all: Retained<CALayer>,
    title: Line,
    detail: Line,
    /// How long the meeting has been recorded.
    secs: Option<Line>,
    does: Option<Button>,
    close: Option<Button>,
    /// Where the time stands, and how wide and high all of it is.
    after: CGFloat,
    size: (f32, f32),
    own: f32,
    x: voice::Spring,
    seen: f32,
}

impl Told {
    fn new(on: &CALayer, note: &Note, with: &Type, scale: CGFloat, max: CGFloat) -> Self {
        let all = group(on);
        all.setOpacity(0.0);
        let title = Look { font: &with.title, colour: &grey(244, 1.0), line: 18.0, lines: 1, wide: 200.0 };
        // First what stands after the words, to know how much room there is for them.
        let mut does = note.does.as_ref().map(|(label, _)| Button::new(&all, label, false, 0.0, &title, scale));
        let mut close = matches!(note.does, Some((_, Act::RecordCall | Act::HearPlaying))).then(|| Button::new(&all, "Not now", true, 0.0, &title, scale));
        let digits = Look { font: &with.digits, colour: &grey(163, 1.0), line: 18.0, lines: 1, wide: 80.0 };
        let secs = (note.mood == Mood::Red).then(|| Line::fixed(&all, "0:00", &digits, scale));
        let buttons = does.as_ref().map_or(0.0, |b| GAP + b.wide) + close.as_ref().map_or(0.0, |b| 4.0 + b.wide);
        let after = if does.is_some() { GAP } else { AFTER };
        let time = secs.as_ref().map_or(0.0, |s| GAP + s.size.width.max(24.0));
        let room = max - TEXT - time - buttons - after - 1.0;
        let wordy = note.mood == Mood::Fails;
        let title = Look { lines: if wordy { 3 } else { 1 }, wide: room, ..title };
        let small = Look { font: &with.small, colour: &grey(166, 1.0), line: 16.0, lines: if wordy { 3 } else { 2 }, wide: room };
        let title = Line::fixed(&all, &note.title, &title, scale);
        let detail = Line::fixed(&all, &note.detail, &small, scale);
        let words = title.size.width.max(detail.size.width).ceil();
        let mut x = TEXT + words + time;
        for b in [&mut does, &mut close].into_iter().flatten() {
            b.at = x + if b.quiet { 4.0 } else { GAP };
            x = b.at + b.wide;
        }
        // The strip is in the middle of the screen: with an even width everything is sharp.
        let wide = ((x + after) / 2.0).ceil() * 2.0;
        let tall = ((title.size.height + detail.size.height + 26.0) / 2.0).ceil() * 2.0;
        Self {
            all,
            title,
            detail,
            secs,
            does,
            close,
            after: TEXT + words + GAP,
            size: ((wide - f64::from(NOTE)) as f32, tall as f32),
            own: 0.0,
            x: voice::Spring::new(-10.0, 620.0, 0.92),
            seen: 0.0,
        }
    }

    fn draw(&mut self, h: CGFloat, over: Option<CGFloat>, with: &Type, shown: bool, dt: f32) {
        self.own += dt;
        self.seen = fades(self.seen, shown, dt);
        self.x.to = 0.0;
        if shown {
            self.x.step(dt);
        }
        self.all.setOpacity(self.seen);
        self.all.setFrame(rect(self.x.x.into(), 0.0, MAX, h));
        let mid = h / 2.0;
        let top = mid + (self.title.size.height + self.detail.size.height) / 2.0;
        self.title.put(TEXT, top - self.title.size.height);
        self.detail.put(TEXT, top - self.title.size.height - self.detail.size.height);
        if let Some(secs) = &mut self.secs {
            let digits = Look { font: &with.digits, colour: &grey(163, 1.0), line: 18.0, lines: 1, wide: 80.0 };
            secs.write(&length(self.own as u64), &digits, secs.scale);
            secs.put(self.after, mid - secs.size.height / 2.0);
        }
        let closes = over.is_some_and(|x| self.close.as_ref().is_some_and(|b| b.holds(x)));
        if let Some(b) = &mut self.does {
            b.draw(mid, over.is_some() && !closes, dt);
        }
        if let Some(b) = &mut self.close {
            b.draw(mid, closes, dt);
        }
    }
}

/// Reads what is heard evenly, although it comes in lumps: a microphone has something every few
/// milliseconds, and the screen wants some at every picture.
struct Reader {
    ear: Arc<Ear>,
    at: f64,
}

impl Reader {
    /// It stays 40 ms behind, so that there is always something to read.
    const BEHIND: f64 = 0.04 * PACE as f64;

    fn next(&mut self, dt: f32) -> Heard {
        let goal = self.ear.count() as f64 - Self::BEHIND;
        self.at += f64::from(dt) * PACE as f64;
        let off = goal - self.at;
        self.at += if off.abs() > 12.0 { off } else { off * (1.0 - (-f64::from(dt) * 5.0).exp()) };
        let i = self.at.max(0.0).floor();
        let k = (self.at.max(0.0) - i) as f32;
        let (a, b) = (self.ear.step(i as u64), self.ear.step(i as u64 + 1));
        Heard { level: a.level + (b.level - a.level) * k, hiss: a.hiss + (b.hiss - a.hiss) * k }
    }
}

define_class!(
    // SAFETY: NSView has no subclassing requirements that matter here, and there is no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "OpenDictateStrip"]
    struct StripView;

    impl StripView {
        /// A click counts although OpenDictate isn't the active app.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            wanted(Hud::clicked);
        }

        /// The same for VoiceOver, which has no mouse.
        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            wanted(Hud::press)
        }

        /// The screen wants another picture.
        #[unsafe(method(tick:))]
        fn tick(&self, _link: &CADisplayLink) {
            tick();
        }
    }
);

impl StripView {
    fn new(mtm: MainThreadMarker, frame: CGRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSView's designated initialiser.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }
}

type OnClick = Box<dyn Fn(Act) + Send + Sync>;
static ON_CLICK: OnceLock<OnClick> = OnceLock::new();

/// Does what somebody wants, if there is something to do.
fn wanted(what: fn(&mut Hud) -> Option<Act>) -> bool {
    let act = HUD.with(|h| h.borrow_mut().as_mut().and_then(what));
    let (Some(act), Some(f)) = (act, ON_CLICK.get()) else { return false };
    f(act);
    true
}

/// What asks for the next picture.
enum Clock {
    Link(Retained<CADisplayLink>),
    /// Before macOS 14
    Timer(Retained<NSTimer>),
}

impl Clock {
    fn new(view: &StripView) -> Self {
        // SAFETY: the view has `tick:`, and everything here stays on the main thread.
        unsafe {
            // Also while a menu is open.
            let (run, mode) = (NSRunLoop::mainRunLoop(), NSRunLoopCommonModes);
            if view.respondsToSelector(sel!(displayLinkWithTarget:selector:)) {
                let link = view.displayLinkWithTarget_selector(view, sel!(tick:));
                link.addToRunLoop_forMode(&run, mode);
                return Self::Link(link);
            }
            let step = RcBlock::new(|_: NonNull<NSTimer>| tick());
            let timer = NSTimer::timerWithTimeInterval_repeats_block(1.0 / 60.0, true, &step);
            run.addTimer_forMode(&timer, mode);
            Self::Timer(timer)
        }
    }

    fn stop(self) {
        match self {
            Self::Link(l) => l.invalidate(),
            Self::Timer(t) => t.invalidate(),
        }
    }
}

/// What stands at the left end of the strip while somebody talks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Beside {
    Nothing,
    /// For how many seconds somebody has talked.
    Time(u64),
    /// That this is a command.
    Task,
    /// What it is asked for.
    Asks,
    /// How to end it.
    Hint,
    /// What was understood so far.
    Live,
    Cancel,
}

/// The threads on their way there, in a window of their own.
struct Sky {
    panel: Retained<NSPanel>,
    canvas: Canvas,
    flight: Flight,
}

struct Hud {
    panel: Retained<NSPanel>,
    view: Retained<StripView>,
    /// Everything of the strip. It comes and goes as one.
    pop: Retained<CALayer>,
    /// What there is to read, up to where the glass ends.
    sheet: Retained<CALayer>,
    light: Option<(Light, Canvas)>,
    /// Without the light: some glass, and a dot for the moon.
    plain: (Retained<CALayer>, Retained<CALayer>),
    scene: Scene,
    story: Story,
    ear: Reader,
    with: Type,
    time: Line,
    hint: Line,
    /// What whoever holds the key for a command is asked, what stands there while it listens, and what
    /// it is about.
    ask: Line,
    task: Line,
    under: Line,
    cancel: Line,
    key: (Retained<CALayer>, Line),
    live: Live,
    /// Seconds it has been silent long enough for the hint.
    hints: f32,
    told: Option<Told>,
    /// What there was to read before. It fades.
    old: Vec<Told>,
    /// The text that is typed, and of which dictation it is.
    landing: Option<(u64, String)>,
    sky: Option<Sky>,

    position: OverlayPosition,
    visible: bool,
    /// The system is in its light clothes.
    day: bool,
    scale: CGFloat,
    /// Where the mouse is on the strip, from its left end.
    over: Option<CGFloat>,
    clicks: bool,
    drawn: Instant,
    /// When the last picture was finished, and how many before it left the main thread no time.
    ready: Instant,
    tight: u8,
    clock: Option<Clock>,
}

thread_local! {
    static HUD: RefCell<Option<Hud>> = const { RefCell::new(None) };
}

type News = Box<dyn FnOnce(&mut Hud) + Send>;

/// What the strip doesn't know yet. The main thread tells it when it comes to it. On a busy computer
/// that can take a while, as one picture follows the other. So the strip looks here before each.
static NEWS: Mutex<VecDeque<News>> = Mutex::new(VecDeque::new());

fn with_hud(f: impl FnOnce(&mut Hud) + Send + 'static) {
    NEWS.lock().push_back(Box::new(f));
    super::on_main(|| {
        HUD.with(|h| match h.borrow_mut().as_mut() {
            Some(hud) => hud.hear(),
            None => NEWS.lock().clear(),
        })
    });
}

fn tick() {
    HUD.with(|h| {
        if let Some(hud) = h.try_borrow_mut().ok().as_mut().and_then(|h| h.as_mut()) {
            hud.hear();
            hud.step();
        }
    });
}

/// Creates the (hidden) panel. `on_click` is called when the user clicks on something in it.
pub fn create(position: OverlayPosition, ear: Arc<Ear>, on_click: impl Fn(Act) + Send + Sync + 'static) {
    let _ = ON_CLICK.set(Box::new(on_click));
    super::on_main(move || {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let hud = Hud::new(mtm, position, ear);
        HUD.with(|h| *h.borrow_mut() = Some(hud));
        // The graphics card needs a moment to get ready. Nobody has to wait for that.
        std::thread::spawn(|| {
            let light = Light::new();
            with_hud(|h| match light {
                Some(light) => {
                    let canvas = light.canvas();
                    h.enlighten(light, canvas);
                }
                None => h.story.plain = true,
            });
        });
    });
}

pub fn show(position: OverlayPosition) {
    with_hud(move |h| h.show(position));
}

pub fn hide() {
    with_hud(|h| h.story.hide());
}

pub fn update(status: &Status) {
    let status = status.clone();
    with_hud(move |h| h.tell(&status));
}

/// The text of a dictation is typed now. The light follows it there.
pub fn lands(session: u64, text: &str) {
    let text = text.to_string();
    with_hud(move |h| h.landing = Some((session, text)));
}

fn panel(mtm: MainThreadMarker, frame: CGRect) -> Retained<NSPanel> {
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(mtm), frame, style, NSBackingStoreType::Buffered, false);
    // SAFETY: we keep our own reference; AppKit must not release the panel on close.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setIgnoresMouseEvents(true);
    panel.setHidesOnDeactivate(false);
    panel.setCanHide(false);
    panel.setBecomesKeyOnlyIfNeeded(true);
    // Above full-screen apps and the Dock. (Set last: `setFloatingPanel` would reset it.)
    panel.setLevel(NSStatusWindowLevel);
    panel.setExcludedFromWindowsMenu(true);
    panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
    panel
}

/// Runs `f` with nothing moving by itself.
fn still(f: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    f();
    CATransaction::commit();
}

impl Hud {
    fn new(mtm: MainThreadMarker, position: OverlayPosition, ear: Arc<Ear>) -> Self {
        let frame = CGRect::new(CGPoint::ZERO, PANEL);
        let panel = panel(mtm, frame);
        let view = StripView::new(mtm, frame);
        view.setWantsLayer(true);
        panel.setContentView(Some(&view));
        let root = view.layer().expect("a view with a layer");
        let pop = group(&root);
        pop.setOpacity(0.0);
        let plain = group(&pop);
        plain.setBackgroundColor(Some(&grey(17, 1.0).CGColor()));
        plain.setBorderColor(Some(&grey(255, 0.16).CGColor()));
        plain.setBorderWidth(0.5);
        let dot = group(&plain);
        dot.setCornerRadius(5.0);
        let sheet = group(&pop);
        sheet.setMasksToBounds(true);
        let key = group(&sheet);
        key.setCornerRadius(5.0);
        key.setBackgroundColor(Some(&grey(255, 0.12).CGColor()));
        key.setOpacity(0.0);
        let mut hud = Self {
            panel,
            view,
            pop,
            plain: (plain, dot),
            light: None,
            scene: Scene::default(),
            story: Story::new(MAX as f32),
            ear: Reader { ear, at: 0.0 },
            with: Type::new(),
            time: Line::new(&sheet),
            hint: Line::new(&sheet),
            ask: Line::new(&sheet),
            task: Line::new(&sheet),
            under: Line::new(&sheet),
            cancel: Line::new(&sheet),
            key: (key.clone(), Line::new(&key)),
            live: Live::new(&sheet),
            sheet,
            hints: 0.0,
            told: None,
            old: vec![],
            landing: None,
            sky: None,
            position,
            visible: false,
            day: false,
            scale: 0.0,
            over: None,
            clicks: false,
            drawn: Instant::now(),
            ready: Instant::now(),
            tight: 0,
            clock: None,
        };
        hud.story.voice.left.jump(TIME);
        hud.fit(2.0);
        hud
    }

    fn enlighten(&mut self, light: Light, canvas: Canvas) {
        self.pop.insertSublayer_atIndex(&canvas.layer, 0);
        self.plain.0.setHidden(true);
        self.light = Some((light, canvas));
        self.fit(self.scale);
    }

    /// Everything for a screen with that many pixels in a point.
    fn fit(&mut self, scale: CGFloat) {
        let same = self.scale == scale;
        self.scale = scale;
        still(|| {
            if !same {
                self.live.wipe();
            }
            // It comes from the edge it is at.
            let edge = if self.position == OverlayPosition::Bottom { BELOW } else { PANEL.height - ABOVE };
            self.pop.setAffineTransform(plainly(1.0, 0.0));
            self.pop.setAnchorPoint(CGPoint::new(0.5, edge / PANEL.height));
            self.pop.setBounds(CGRect::new(CGPoint::ZERO, PANEL));
            self.pop.setPosition(CGPoint::new(PANEL.width / 2.0, edge));
            if let Some((light, canvas)) = &mut self.light {
                light.set_scale(scale);
                canvas.fit(PANEL, scale);
                canvas.layer.setFrame(CGRect::new(CGPoint::ZERO, PANEL));
            }
            let (says, key) = (grey(201, 1.0), grey(163, 1.0));
            self.cancel.write("Cancel", &Look { font: &self.with.cancel, colour: &says, line: 18.0, lines: 1, wide: 120.0 }, scale);
            self.ask.write(story::ASKS, &Look { font: &self.with.says, colour: &says, line: 18.0, lines: 1, wide: 240.0 }, scale);
            let blue = NSColor::colorWithSRGBRed_green_blue_alpha(0.663, 0.769, 1.0, 1.0);
            self.task.write("Command", &Look { font: &self.with.task, colour: &blue, line: 18.0, lines: 1, wide: 120.0 }, scale);
            self.key.1.write("esc", &Look { font: &self.with.key, colour: &key, line: 14.0, lines: 1, wide: 60.0 }, scale);
            self.key.1.put(5.0, 2.0);
            self.key.1.fade(true, 1.0);
        });
    }

    /// Puts the panel at the bottom (or top) centre of a screen.
    fn place(&mut self, screen: &NSScreen) {
        let vf = screen.visibleFrame();
        let x = (vf.origin.x + (vf.size.width - PANEL.width) / 2.0).round();
        let y = match self.position {
            OverlayPosition::Bottom => vf.origin.y + EDGE_MARGIN - BELOW,
            OverlayPosition::Top => vf.origin.y + vf.size.height - EDGE_MARGIN - PANEL.height + ABOVE,
        };
        self.panel.setFrame_display(rect(x, y.round(), PANEL.width, PANEL.height), false);
        self.story.voice.max = (vf.size.width - 24.0).min(MAX) as f32;
        self.fit(screen.backingScaleFactor());
    }

    fn show(&mut self, position: OverlayPosition) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        // Where the mouse is, somebody works.
        let mouse = NSEvent::mouseLocation();
        let Some(screen) = NSScreen::screens(mtm).iter().find(|s| holds(&s.frame(), mouse)).or_else(|| NSScreen::mainScreen(mtm)) else { return };
        // It may be there from before, but on another screen, or on one that is gone.
        let here = self.panel.screen().is_some_and(|s| s.frame() == screen.frame());
        if self.story.voice.doing == Doing::Listen {
            self.ask_early();
        }
        if self.visible && here && position == self.position {
            return;
        }
        self.position = position;
        self.place(&screen);
        self.day = !NSApplication::sharedApplication(mtm).effectiveAppearance().name().to_string().contains("Dark");
        if !self.visible {
            self.visible = true;
            self.panel.orderFrontRegardless();
            self.wake();
        }
    }

    fn tell(&mut self, status: &Status) {
        self.story.voice.calm = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        // Words come several times a second. Nobody wants to be told each time.
        let quiet = status.phase == "recording" && status.live.is_some() && self.story.talks(status.session);
        self.story.tell(status);
        if self.story.voice.doing == Doing::Listen && self.story.voice.t == 0.0 {
            self.hints = 0.0;
            still(|| self.live.clear());
        }
        if let Some(words) = status.live.as_ref().filter(|_| self.story.talks(status.session)) {
            if let Some(left) = live::leftward(words) {
                self.story.voice.turn(left);
            }
            let room = live::room(self.story.voice.max, self.voice_room(), H);
            still(|| self.live.set(words, room, &Pen { font: &self.with.live, scale: self.scale }));
        }
        if self.visible && status.step == Some("transcribing") {
            self.ask_early();
        }
        if !quiet {
            self.aloud(status);
        }
    }

    /// How much the voice keeps beside the words.
    fn voice_room(&self) -> f32 {
        if self.story.plain { live::PLAIN } else { live::VOICE }
    }

    /// The same place from the other end, where the voice runs the other way.
    fn turned(&self, x: CGFloat, wide: CGFloat) -> CGFloat {
        let v = &self.story.voice;
        if v.turned() { CGFloat::from(v.w.x) - x - wide } else { x }
    }

    /// Some apps need a while before they can say where a text is.
    fn ask_early(&self) {
        if !self.story.voice.calm {
            caret::wake();
        }
    }

    /// For VoiceOver. It reads aloud at once what there is to read: whoever doesn't see the strip won't look for it.
    fn aloud(&self, status: &Status) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let note = Note::of(status);
        let text = note.as_ref().map(|n| format!("{} {}", n.title, n.detail).trim().to_string()).or_else(|| status.message.clone()).unwrap_or_default();
        let does = note.as_ref().and_then(|n| n.does.as_ref()).map(|(name, _)| NSString::from_str(&format!("{text} {name}")));
        let text = NSString::from_str(&text);
        // SAFETY: a text and a number are what AppKit wants there.
        unsafe {
            self.view.setAccessibilityElement(!text.is_empty());
            self.view.setAccessibilityRole(Some(if does.is_some() { NSAccessibilityButtonRole } else { NSAccessibilityStaticTextRole }));
            self.view.setAccessibilityLabel(does.as_deref());
            self.view.setAccessibilityValue(does.is_none().then_some(&text));
            if note.is_some() {
                let high = NSNumber::new_isize(NSAccessibilityPriorityLevel::High.0);
                let info = NSDictionary::from_slices::<NSString>(&[NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey], &[&text as &AnyObject, &high]);
                NSAccessibilityPostNotificationWithUserInfo(&NSApplication::sharedApplication(mtm), NSAccessibilityAnnouncementRequestedNotification, Some(&info));
            }
        }
    }

    fn clicked(&mut self) -> Option<Act> {
        let x = self.over?;
        if self.story.voice.doing == Doing::Listen {
            return (self.turned(x, 0.0) <= INSET + self.cancels() + GAP).then_some(Act::Cancel);
        }
        let closes = self.told.as_ref().is_some_and(|t| t.close.as_ref().is_some_and(|b| b.holds(x)));
        self.press().filter(|_| !closes)
    }

    /// What the button on it does.
    fn press(&mut self) -> Option<Act> {
        let (_, act) = self.story.note.as_mut()?.does.take()?;
        // The strip goes on to show how it is getting on.
        if act != Act::Retry {
            self.story.away();
        }
        Some(act)
    }

    fn wake(&mut self) {
        if self.clock.is_none() {
            self.drawn = Instant::now();
            self.clock = Some(Clock::new(&self.view));
        }
    }

    fn hear(&mut self) {
        loop {
            let Some(f) = NEWS.lock().pop_front() else { return };
            f(self);
        }
    }

    fn step(&mut self) {
        // Where one picture follows the other, one is left out now and then. Otherwise the main thread
        // would come to nothing else, and the sound at the end of a dictation would be late.
        self.tight = if self.ready.elapsed() < Duration::from_millis(2) { self.tight + 1 } else { 0 };
        if self.tight == 3 {
            self.tight = 0;
            return;
        }
        let dt = self.drawn.elapsed().as_secs_f32().min(0.05);
        self.drawn = Instant::now();
        self.mouse();
        let heard = self.ear.next(dt);
        self.advance(dt, heard);
        let flies = self.fly_on(dt);
        if !self.story.voice.there() && !flies && self.story.note.is_none() {
            self.rest();
        }
        self.ready = Instant::now();
    }

    /// Nothing is seen any more.
    fn rest(&mut self) {
        if let Some(clock) = self.clock.take() {
            clock.stop();
        }
        self.panel.setIgnoresMouseEvents(true);
        self.panel.orderOut(None);
        for t in self.told.take().into_iter().chain(self.old.drain(..)) {
            t.all.removeFromSuperlayer();
        }
        if let Some((light, _)) = &mut self.light {
            light.tidy();
        }
        (self.visible, self.clicks, self.over) = (false, false, None);
    }

    /// Where the strip is in its panel.
    fn frame(&self) -> CGRect {
        let v = &self.story.voice;
        let (w, h) = (CGFloat::from(v.w.x), CGFloat::from(v.h.x));
        let y = if self.position == OverlayPosition::Bottom { BELOW } else { PANEL.height - ABOVE - h };
        rect((PANEL.width - w) / 2.0 + CGFloat::from(v.x.x), y, w, h)
    }

    /// The mouse goes through all of it, unless it is where it can do something.
    fn mouse(&mut self) {
        let (m, at, f) = (NSEvent::mouseLocation(), self.panel.frame().origin, self.frame());
        let p = CGPoint::new(m.x - at.x, m.y - at.y);
        let v = &self.story.voice;
        let can = !v.leaves() && v.there() && (v.doing == Doing::Listen || self.story.note.as_ref().is_some_and(|n| n.does.is_some()));
        self.over = (can && holds(&f, p)).then_some(p.x - f.origin.x);
        if self.clicks != self.over.is_some() {
            self.clicks = self.over.is_some();
            self.panel.setIgnoresMouseEvents(!self.clicks);
        }
    }

    /// How wide "Cancel esc" is.
    fn cancels(&self) -> CGFloat {
        self.cancel.size.width + 7.0 + self.key.1.size.width + 10.0
    }

    fn advance(&mut self, dt: f32, heard: Heard) {
        let v = &self.story.voice;
        let listens = v.doing == Doing::Listen && !v.leaves();
        let star = v.star();
        // What stands at the left while somebody talks.
        let live = listens && self.live.some() && (v.silent < live::RESTS || self.story.plain);
        let beside = if !listens {
            Beside::Nothing
        } else if self.over.is_some() {
            Beside::Cancel
        } else if live {
            Beside::Live
        } else if star && !v.heard() && (self.story.hint.is_none() || v.t < SHY) {
            // Whoever holds the key for a command is asked for it, until the first word.
            Beside::Asks
        } else if self.story.hint.is_some() && v.silent > PAUSE && v.t > 1.4 {
            Beside::Hint
        } else if v.w.x > if star { 190.0 } else { 168.0 } {
            if star { Beside::Task } else { Beside::Time(v.t as u64) }
        } else {
            Beside::Nothing
        };
        self.hints = if matches!(beside, Beside::Asks | Beside::Hint) { self.hints + dt } else { 0.0 };
        // What was said a while ago makes room for it.
        let wide = match beside {
            Beside::Cancel => self.cancels(),
            Beside::Asks => self.ask.size.width,
            Beside::Hint => self.hint.size.width,
            _ => 0.0,
        } as f32;
        let (long, voice) = (self.live.long(), self.voice_room());
        let v = &mut self.story.voice;
        let room = live::room(v.max, voice, H);
        v.need = if wide > 0.0 { ((wide + 36.0 + H) / 2.0).ceil() * 2.0 } else { 0.0 };
        if live {
            // Also while the mouse is on it. It would be beside a strip that gets smaller.
            v.need = v.need.max(live::need(long, v.max, voice, H));
        }
        v.left.to = match beside {
            Beside::Live => long.min(room) + 4.0,
            _ if wide > 0.0 => wide + 4.0,
            _ if star => self.task.size.width as f32 + 16.0,
            _ => TIME,
        };
        if v.under.to > 0.0 {
            v.room = self.under.size.width as f32;
        }
        let cue = match &mut self.light {
            Some((light, _)) => self.story.step(dt, heard, light),
            None => self.story.step(dt, heard, &mut voice::Blank),
        };
        still(|| {
            match cue {
                Some(Cue::Measure) => self.measure(),
                Some(Cue::Flies) => self.flies(),
                None => {}
            }
            self.write(beside, dt);
            self.draw(dt);
            let v = &self.story.voice;
            if !listens && !self.live.seen() {
                return self.live.clear();
            }
            let wide = live::share(long, v.w.x, v.max, voice, H);
            let place = Place { strip: v.w.x.into(), wide, mid: CGFloat::from(v.h.x) / 2.0, turned: v.turned(), calm: v.calm };
            self.live.step(dt, beside == Beside::Live, room, &place, &Pen { font: &self.with.live, scale: self.scale });
        });
    }

    /// There is something else to read.
    fn measure(&mut self) {
        let Some(note) = &self.story.note else { return };
        let told = Told::new(&self.sheet, note, &self.with, self.scale, self.story.voice.max.into());
        let (wide, tall) = told.size;
        self.old.extend(self.told.replace(told));
        self.story.measured(wide, tall);
    }

    fn write(&mut self, beside: Beside, dt: f32) {
        if let Beside::Time(secs) = beside {
            let colour = grey(163, 1.0);
            self.time.write(&length(secs), &Look { font: &self.with.digits, colour: &colour, line: 18.0, lines: 1, wide: 80.0 }, self.scale);
        }
        if let Some(hint) = &self.story.hint {
            let colour = grey(201, 1.0);
            self.hint.write(hint, &Look { font: &self.with.says, colour: &colour, line: 18.0, lines: 1, wide: 420.0 }, self.scale);
        }
        if let Some(under) = self.story.under {
            let colour = grey(166, 1.0);
            self.under.write(under, &Look { font: &self.with.small, colour: &colour, line: 16.0, lines: 1, wide: 420.0 }, self.scale);
        }
        self.time.fade(matches!(beside, Beside::Time(_)), dt);
        self.task.fade(beside == Beside::Task, dt);
        // The voice leaves first.
        self.hint.fade(beside == Beside::Hint && self.hints > 0.2, dt);
        self.ask.fade(beside == Beside::Asks && self.hints > 0.1, dt);
        self.cancel.fade(beside == Beside::Cancel, dt);
        self.key.0.setOpacity(self.cancel.seen);
        let v = &self.story.voice;
        self.under.fade(v.under.to > 0.0 && v.own() > 0.12, dt);
    }

    fn draw(&mut self, dt: f32) {
        let v = &self.story.voice;
        v.scene(&mut self.scene);
        let b = v.born.x;
        let bottom = self.position == OverlayPosition::Bottom;
        self.pop.setOpacity((b * 1.7).clamp(0.0, 1.0));
        let away = if bottom { -30.0 } else { 30.0 } * CGFloat::from(1.0 - b);
        self.pop.setAffineTransform(if v.calm { plainly(1.0, 0.0) } else { plainly(0.55 + 0.45 * CGFloat::from(b), away) });
        let f = self.frame();
        let mid = f.size.height / 2.0;
        self.sheet.setFrame(f);
        self.sheet.setCornerRadius(mid.min(28.0));
        if let Some((light, canvas)) = &mut self.light {
            let at = [v.x.x, (PANEL.height / 2.0 - f.origin.y - mid) as f32];
            light.strip(canvas, &self.scene, at, self.day);
        } else {
            let (glass, dot) = &self.plain;
            glass.setFrame(f);
            glass.setCornerRadius(mid.min(28.0));
            dot.setFrame(rect(f.size.width / 2.0 + CGFloat::from(v.moon()) - 5.0, mid - 5.0, 10.0, 10.0));
            let [r, g, b] = self.scene.ink.map(CGFloat::from);
            dot.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0).CGColor()));
        }
        for line in [&self.time, &self.hint, &self.ask, &self.task, &self.cancel] {
            line.put(self.turned(INSET, line.size.width), mid - 9.0);
        }
        let there = v.under.x;
        self.under.put(v.begins().into(), mid - CGFloat::from(v.below() * there + (1.0 - there) * 4.0) - 8.0);
        let key = &self.key.1.size;
        let wide = key.width + 10.0;
        self.key.0.setFrame(rect(self.turned(INSET + self.cancel.size.width + 7.0, wide), mid - 9.0, wide, key.height + 3.0));
        // As soon as the moon is out of the way.
        let v = &self.story.voice;
        let shown = v.doing == Doing::Note && v.own() > 0.09 && v.moon() + v.w.x / 2.0 + R < NOTE + 6.0;
        if let Some(t) = &mut self.told {
            t.draw(f.size.height, self.over, &self.with, shown, dt);
        }
        self.old.retain_mut(|t| {
            t.draw(f.size.height, None, &self.with, false, dt);
            let there = t.seen > 0.0;
            if !there {
                t.all.removeFromSuperlayer();
            }
            there
        });
    }

    /// The text leaves the strip. Where to is asked now that it is there.
    fn flies(&mut self) {
        let session = self.story.session;
        #[cfg(debug_assertions)]
        if let Some(lines) = photos::landing() {
            return self.fly(session, &lines);
        }
        let Some((_, text)) = self.landing.take().filter(|l| l.0 == session && !self.story.voice.calm) else { return };
        if self.light.is_none() {
            return;
        }
        std::thread::spawn(move || {
            let Some(found) = caret::find(&text).filter(|f| !f.lines.is_empty()) else { return };
            let lines = found.lines.clone();
            with_hud(move |h| h.fly(session, &lines));
            // It doesn't wait for that. Mostly it is known before anything is seen.
            if let Some(day) = found.is_by_day() {
                with_hud(move |h| h.flies_over(session, day));
            }
        });
    }

    /// Where the moon is on the screen, counted from the top left of the first one.
    fn moon(&self, mtm: MainThreadMarker) -> CGPoint {
        let (at, f) = (self.panel.frame().origin, self.frame());
        let v = &self.story.voice;
        let x = at.x + PANEL.width / 2.0 + CGFloat::from(v.x.x + v.moon());
        CGPoint::new(x, first_screen(mtm) - at.y - f.origin.y - f.size.height / 2.0)
    }

    /// The light suits what it flies over, whatever the Mac looks like.
    fn flies_over(&mut self, session: u64, day: bool) {
        if let Some(sky) = self.sky.as_mut().filter(|_| self.story.session == session) {
            sky.flight.turn(if day { DAY } else { NIGHT });
        }
    }

    fn fly(&mut self, session: u64, lines: &[CGRect]) {
        let v = &self.story.voice;
        // It took too long to find out, or something else happens already.
        if self.story.session != session || !matches!(v.doing, Doing::Goes | Doing::Done) || v.own() > 0.3 {
            log::debug!("too late to fly: {:?} for {:.2} s", v.doing, v.own());
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else { return };
        let (Some(screen), Some((light, _))) = (self.panel.screen(), &self.light) else { return };
        let (a, high) = (self.moon(mtm), first_screen(mtm));
        let s = screen.frame();
        // The same screen, counted from the top left.
        let s = rect(s.origin.x, high - s.origin.y - s.size.height, s.size.width, s.size.height);
        let b = lines[0];
        if !holds(&s, b.origin) {
            return;
        }
        let end = |r: &CGRect| (r.origin.x + r.size.width, r.origin.y + r.size.height);
        let (right, low) = lines.iter().map(end).fold(end(&b), |x, y| (x.0.max(y.0), x.1.max(y.1)));
        let left = lines.iter().fold(b.origin.x, |x, r| x.min(r.origin.x));
        const PAD: CGFloat = 70.0;
        let x0 = (a.x.min(left - 120.0) - PAD).max(s.origin.x).floor();
        let y0 = (a.y.min(b.origin.y) - PAD).max(s.origin.y).floor();
        let x1 = (right.max(a.x + 230.0) + PAD).min(end(&s).0).ceil();
        let y1 = (low.max(a.y) + PAD).min(end(&s).1).ceil();
        let size = CGSize::new((x1 - x0).max(8.0), (y1 - y0).max(8.0));
        let lines = lines.iter().map(|r| Rect { x: (r.origin.x - x0) as f32, y: (r.origin.y - y0) as f32, w: r.size.width as f32, h: r.size.height as f32 }).collect();
        let flight = Flight::new(lines, (end(&s).0 - x0) as f32, if self.day { DAY } else { NIGHT }, FAR);
        let mut canvas = light.canvas();
        // A whole screen of it is a lot to paint, and it is only thin lines.
        let most = (6_000_000.0 / (size.width * size.height)).sqrt();
        canvas.fit(size, self.scale.min(most));
        canvas.layer.setFrame(CGRect::new(CGPoint::ZERO, size));
        let panel = panel(mtm, rect(x0, high - y1, size.width, size.height));
        let view = NSView::initWithFrame(NSView::alloc(mtm), CGRect::new(CGPoint::ZERO, size));
        view.setWantsLayer(true);
        if let Some(root) = view.layer() {
            root.addSublayer(&canvas.layer);
        }
        panel.setContentView(Some(&view));
        panel.orderWindow_relativeTo(NSWindowOrderingMode::Below, self.panel.windowNumber());
        if let Some(old) = self.sky.replace(Sky { panel, canvas, flight }) {
            old.panel.orderOut(None);
        }
    }

    /// Whether something still flies.
    fn fly_on(&mut self, dt: f32) -> bool {
        let (Some(mtm), Some(sky)) = (MainThreadMarker::new(), &self.sky) else { return false };
        let (a, f) = (self.moon(mtm), sky.panel.frame());
        let top = first_screen(mtm) - f.origin.y - f.size.height;
        let from = ((a.x - f.origin.x) as f32, (a.y - top) as f32);
        let (Some(sky), Some((light, _))) = (&mut self.sky, &mut self.light) else { return false };
        if sky.flight.step(dt, from) {
            light.threads(&sky.canvas, &sky.flight.knots, &sky.flight.strips);
            return true;
        }
        if let Some(sky) = self.sky.take() {
            sky.panel.orderOut(None);
        }
        false
    }
}

/// How high the screen is that everything is counted from.
fn first_screen(mtm: MainThreadMarker) -> CGFloat {
    NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height)
}

/// As large as `s` says, and `up` points higher.
fn plainly(s: CGFloat, up: CGFloat) -> CGAffineTransform {
    CGAffineTransform { a: s, b: 0.0, c: 0.0, d: s, tx: 0.0, ty: up }
}

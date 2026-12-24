//! The strip shown at the edge of the screen while listening and working, drawn with AppKit and
//! Core Animation. (On Linux and Windows it is a small web view: `src/components/Strip.tsx`.)
//!
//! It is a borderless, non-activating panel: it can never take keyboard focus (so pasted text
//! always lands in the app you are typing in), it floats above full-screen apps and on every
//! Space, survives "Hide OpenDictate" (⌘H), and costs no web view. The mouse goes through it,
//! unless there is something to click.

use std::{
    cell::RefCell,
    ptr::NonNull,
    sync::OnceLock,
    time::Instant,
};

use block2::RcBlock;
use objc2::{define_class, msg_send, rc::Retained, runtime::AnyObject, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSColor, NSEvent, NSFont, NSFontWeightRegular, NSLineBreakMode, NSPanel, NSScreen, NSStatusWindowLevel,
    NSTextField, NSView, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSArray, NSNumber, NSString};
use objc2_quartz_core::{kCAAnimationDiscrete, kCACornerCurveContinuous, CAKeyframeAnimation, CALayer, CAMediaTiming, CATransaction};

use crate::{
    engine::{Act, Mode, Status},
    settings::OverlayPosition,
};

const PANEL_W: CGFloat = 540.0;
const PANEL_H: CGFloat = 120.0;
/// Room around the strip for its shadow.
const PAD: CGFloat = 24.0;
const STRIP_H: CGFloat = 40.0;
const MAX_W: CGFloat = 448.0;
const INSET: CGFloat = 14.0;
const GAP: CGFloat = 12.0;
const DOT: CGFloat = 8.0;
const BARS: usize = 30;
const BAR: CGFloat = 2.0;
const WAVE_H: CGFloat = 22.0;
/// The bars, a little room, and the text cursor they run into.
const WAVE_W: CGFloat = BARS as CGFloat * 2.0 * BAR + 6.0;
const TEXT_H: CGFloat = 17.0;
const SMALL_H: CGFloat = 15.0;
/// Distance between the strip and the Dock / menu bar.
const EDGE_MARGIN_BOTTOM: CGFloat = 36.0;
const EDGE_MARGIN_TOP: CGFloat = 18.0;

type Colour = (u8, u8, u8, CGFloat);
const GROUND: Colour = (28, 28, 30, 1.0);
const EDGE: Colour = (255, 255, 255, 0.14);
const WHITE: Colour = (245, 245, 247, 1.0);
const FAINT: Colour = (165, 165, 168, 1.0);
const RED: Colour = (255, 81, 71, 1.0);
const AMBER: Colour = (240, 180, 94, 1.0);

fn colour((r, g, b, a): Colour) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(r as CGFloat / 255.0, g as CGFloat / 255.0, b as CGFloat / 255.0, a)
}

fn cg(c: Colour) -> Retained<CGColor> {
    colour(c).CGColor()
}

fn rect(x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

fn label(mtm: MainThreadMarker, size: CGFloat, c: Colour) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    // SAFETY: AppKit font weight constant.
    l.setFont(Some(&NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightRegular })));
    l.setTextColor(Some(&colour(c)));
    l.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    l.setMaximumNumberOfLines(1);
    l
}

/// Fills a label and returns how much room it wants, in at most `lines` lines of `max` points.
fn fill(l: &NSTextField, text: &str, lines: isize, max: CGFloat) -> CGSize {
    l.setHidden(text.is_empty());
    if text.is_empty() {
        return CGSize::new(0.0, 0.0);
    }
    l.setMaximumNumberOfLines(lines);
    l.setLineBreakMode(if lines > 1 { NSLineBreakMode::ByWordWrapping } else { NSLineBreakMode::ByTruncatingTail });
    l.setStringValue(&NSString::from_str(text));
    l.setPreferredMaxLayoutWidth(max);
    let s = l.fittingSize();
    CGSize::new(s.width.ceil().min(max), s.height.ceil())
}

fn layer_of(view: &NSView) -> Retained<CALayer> {
    view.setWantsLayer(true);
    view.layer().expect("layer-backed view")
}

fn block(c: Colour) -> Retained<CALayer> {
    let l = CALayer::layer();
    l.setBackgroundColor(Some(&cg(c)));
    l
}

/// On and off, like the cursor in a text field.
fn blink(layer: &CALayer) {
    let anim = CAKeyframeAnimation::animationWithKeyPath(Some(&NSString::from_str("opacity")));
    let (on, off) = (NSNumber::new_f64(1.0), NSNumber::new_f64(0.0));
    let (on, off): (&AnyObject, &AnyObject) = (&on, &off);
    // SAFETY: numbers are what the opacity of a layer is animated with.
    unsafe {
        anim.setValues(Some(&NSArray::from_slice(&[on, off])));
        anim.setCalculationMode(kCAAnimationDiscrete);
    }
    anim.setDuration(1.1);
    anim.setRepeatCount(f32::INFINITY);
    layer.addAnimation_forKey(&anim, Some(&NSString::from_str("blink")));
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
            let act = HUD.with(|h| h.borrow_mut().as_mut().and_then(Hud::clicked));
            if let (Some(act), Some(f)) = (act, ON_CLICK.get()) {
                f(act);
            }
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

struct Hud {
    panel: Retained<NSPanel>,
    strip: Retained<StripView>,
    /// A meeting is being recorded.
    dot: Retained<CALayer>,
    /// "Command", in front of the wave.
    lead: Retained<NSTextField>,
    wave: Retained<NSView>,
    bars: Vec<Retained<CALayer>>,
    levels: [CGFloat; BARS],
    title: Retained<NSTextField>,
    /// Behind the text while it is being worked on.
    caret: Retained<CALayer>,
    detail: Retained<NSTextField>,
    /// At the end: the time, or a word about what happened.
    tail: Retained<NSTextField>,
    status: Option<Status>,
    session_started: Instant,
    session: u64,
    shown_secs: u64,
    visible: bool,
    /// Bumped on every show/hide so a fade-out that finishes late doesn't hide a newer strip.
    generation: u64,
    position: OverlayPosition,
    frame: CGRect,
}

thread_local! {
    static HUD: RefCell<Option<Hud>> = const { RefCell::new(None) };
}

fn with_hud(f: impl FnOnce(&mut Hud) + Send + 'static) {
    super::on_main(move || {
        HUD.with(|h| {
            if let Some(hud) = h.borrow_mut().as_mut() {
                f(hud)
            }
        })
    });
}

/// Creates the (hidden) panel. `on_click` is called when the user clicks on a notice that asks
/// for it.
pub fn create(position: OverlayPosition, on_click: impl Fn(Act) + Send + Sync + 'static) {
    let _ = ON_CLICK.set(Box::new(on_click));
    super::on_main(move || {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let hud = Hud::new(mtm, position);
        HUD.with(|h| *h.borrow_mut() = Some(hud));
    });
}

pub fn show(position: OverlayPosition) {
    with_hud(move |h| h.show(position));
}

pub fn hide() {
    with_hud(|h| h.hide());
}

pub fn update(status: &Status) {
    let status = status.clone();
    with_hud(move |h| h.set_status(status));
}

pub fn level(value: f32) {
    with_hud(move |h| h.push_level(value));
}

impl Hud {
    fn new(mtm: MainThreadMarker, position: OverlayPosition) -> Self {
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect(0.0, 0.0, PANEL_W, PANEL_H),
            style,
            NSBackingStoreType::Buffered,
            false,
        );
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
        panel.setHasShadow(true);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setCanHide(false);
        panel.setBecomesKeyOnlyIfNeeded(true);
        // Above full-screen apps and the Dock. (Set last: `setFloatingPanel` would reset it.)
        panel.setLevel(NSStatusWindowLevel);
        panel.setExcludedFromWindowsMenu(true);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        // SAFETY: the appearance name is an AppKit constant.
        let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
        panel.setAppearance(dark.as_deref());
        panel.setAlphaValue(0.0);

        let root = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, PANEL_W, PANEL_H));
        layer_of(&root);
        panel.setContentView(Some(&root));

        let strip = StripView::new(mtm, rect(0.0, 0.0, 260.0, STRIP_H));
        let ground = layer_of(&strip);
        ground.setBackgroundColor(Some(&cg(GROUND)));
        ground.setBorderColor(Some(&cg(EDGE)));
        ground.setBorderWidth(1.0);
        ground.setCornerRadius(10.0);
        // SAFETY: Core Animation constant.
        ground.setCornerCurve(unsafe { kCACornerCurveContinuous });
        ground.setMasksToBounds(true);
        root.addSubview(&strip);

        let dot = block(RED);
        dot.setCornerRadius(DOT / 2.0);
        ground.addSublayer(&dot);
        let caret = block(RED);
        ground.addSublayer(&caret);

        // What is heard, running into a text cursor.
        let wave = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, WAVE_W, WAVE_H));
        let wave_layer = layer_of(&wave);
        let bars: Vec<_> = (0..BARS)
            .map(|_| {
                let bar = block(WHITE);
                wave_layer.addSublayer(&bar);
                bar
            })
            .collect();
        let x = BARS as CGFloat * 2.0 * BAR + 1.0;
        for part in [rect(x, 0.0, 2.0, WAVE_H), rect(x - 1.0, 0.0, 4.0, 1.5), rect(x - 1.0, WAVE_H - 1.5, 4.0, 1.5)] {
            let l = block(RED);
            l.setFrame(part);
            wave_layer.addSublayer(&l);
        }
        strip.addSubview(&wave);

        let lead = label(mtm, 13.0, FAINT);
        let title = label(mtm, 13.0, WHITE);
        let detail = label(mtm, 12.0, FAINT);
        let tail = label(mtm, 13.0, FAINT);
        // SAFETY: AppKit font weight constant.
        tail.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(13.0, unsafe { NSFontWeightRegular })));
        for l in [&lead, &title, &detail, &tail] {
            strip.addSubview(l);
        }

        let hud = Hud {
            panel,
            strip,
            dot,
            lead,
            wave,
            bars,
            levels: [0.0; BARS],
            title,
            caret,
            detail,
            tail,
            status: None,
            session_started: Instant::now(),
            session: 0,
            shown_secs: u64::MAX,
            visible: false,
            generation: 0,
            position,
            frame: rect(0.0, 0.0, 0.0, 0.0),
        };
        hud.draw_wave();
        hud.place();
        hud
    }

    /// Puts the panel at the bottom (or top) centre of the screen the mouse is on.
    fn place(&self) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let mouse = NSEvent::mouseLocation();
        let screens = NSScreen::screens(mtm);
        let inside = |s: &NSScreen| {
            let f = s.frame();
            mouse.x >= f.origin.x && mouse.x <= f.origin.x + f.size.width && mouse.y >= f.origin.y && mouse.y <= f.origin.y + f.size.height
        };
        let screen = screens.iter().find(|s| inside(s)).or_else(|| NSScreen::mainScreen(mtm));
        let Some(screen) = screen else { return };
        let vf = screen.visibleFrame();
        let x = (vf.origin.x + (vf.size.width - PANEL_W) / 2.0).round();
        let y = match self.position {
            OverlayPosition::Bottom => vf.origin.y + EDGE_MARGIN_BOTTOM - PAD,
            OverlayPosition::Top => vf.origin.y + vf.size.height - EDGE_MARGIN_TOP - PANEL_H + PAD,
        };
        self.panel.setFrame_display(rect(x, y.round(), PANEL_W, PANEL_H), false);
    }

    fn fade(&self, to: CGFloat, secs: f64, done: impl Fn() + 'static) {
        let panel = self.panel.clone();
        let changes = RcBlock::new(move |ctx: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes a context that is valid for the duration of the block.
            unsafe { ctx.as_ref() }.setDuration(secs);
            panel.animator().setAlphaValue(to);
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&RcBlock::new(done)));
    }

    fn show(&mut self, position: OverlayPosition) {
        self.generation += 1;
        if self.visible && position == self.position {
            return;
        }
        let was_visible = self.visible;
        self.position = position;
        self.visible = true;
        self.place();
        self.layout();
        if !was_visible {
            self.panel.orderFrontRegardless();
            self.fade(1.0, 0.12, || {});
        }
    }

    fn hide(&mut self) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.generation += 1;
        let generation = self.generation;
        self.panel.setIgnoresMouseEvents(true);
        self.fade(0.0, 0.18, move || {
            HUD.with(|h| {
                if let Ok(mut h) = h.try_borrow_mut() {
                    if let Some(hud) = h.as_mut().filter(|hud| hud.generation == generation && !hud.visible) {
                        hud.panel.orderOut(None);
                        hud.caret.removeAllAnimations();
                    }
                }
            });
        });
    }

    fn clicked(&mut self) -> Option<Act> {
        let act = self.status.as_mut()?.act.take()?;
        self.hide();
        Some(act)
    }

    fn set_status(&mut self, status: Status) {
        if status.phase == "recording" && status.session != self.session {
            self.session = status.session;
            self.session_started = Instant::now();
            self.shown_secs = u64::MAX;
            self.levels = [0.0; BARS];
            self.draw_wave();
        }
        self.status = Some(status);
        self.layout();
    }

    fn push_level(&mut self, level: f32) {
        if self.status.as_ref().map(|s| s.phase) != Some("recording") {
            return;
        }
        self.levels.rotate_left(1);
        self.levels[BARS - 1] = ((level.max(0.0) as CGFloat).sqrt() * 3.2).min(1.0);
        self.draw_wave();
        let secs = self.session_started.elapsed().as_secs();
        if secs != self.shown_secs {
            self.shown_secs = secs;
            // Below ten minutes, the time always takes the same room.
            if secs < 600 {
                self.tail.setStringValue(&NSString::from_str(&length(secs)));
            } else {
                self.layout();
            }
        }
    }

    fn draw_wave(&self) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for (i, (bar, v)) in self.bars.iter().zip(self.levels).enumerate() {
            let h = ((v * (WAVE_H - 2.0)) / 2.0).round().max(1.0) * 2.0;
            bar.setFrame(rect(i as CGFloat * 2.0 * BAR, (WAVE_H - h) / 2.0, BAR, h));
            bar.setOpacity(if v > 0.04 { 0.35 + 0.65 * (i + 1) as f32 / BARS as f32 } else { 0.25 });
        }
        CATransaction::commit();
    }

    /// Fills in what the current status has to say, and sizes the strip around it.
    fn layout(&mut self) {
        let Some(s) = self.status.clone() else { return };
        let recording = s.phase == "recording";
        let processing = s.phase == "processing";
        let problem = s.phase == "error" || s.about == "error";
        let command = matches!(s.mode, Mode::Command | Mode::Action);
        let line = |t: &Option<String>| t.as_deref().unwrap_or_default().replace('\n', " ");

        let (mut lead, mut title, mut detail, mut tail) = (String::new(), String::new(), String::new(), String::new());
        match s.phase {
            "recording" => {
                if command {
                    lead = "Command".into();
                }
                self.shown_secs = self.session_started.elapsed().as_secs();
                tail = length(self.shown_secs);
            }
            "processing" => {
                title = s.message.as_deref().unwrap_or("Working").to_string();
                if let Some(n) = s.selection_chars.filter(|n| *n > 0) {
                    tail = format!("{} characters", thousands(n));
                }
            }
            "done" => {
                title = line(&s.preview);
                if title.is_empty() {
                    title = line(&s.message);
                } else if s.message.as_deref() == Some("Copied to clipboard") {
                    tail = "Copied".into();
                }
            }
            "error" => {
                title = s.message.as_deref().unwrap_or("That didn’t work.").to_string();
                if s.retryable {
                    let from = if crate::tray::shown() { "the menu bar" } else { "the OpenDictate window" };
                    detail = format!("Your recording was kept. Try again from {from}.");
                }
            }
            "notice" => {
                title = line(&s.message);
                detail = line(&s.detail);
            }
            _ => title = s.message.as_deref().unwrap_or("Cancelled").to_string(),
        }

        CATransaction::begin();
        CATransaction::setDisableActions(true);

        // Measure, from what has to be there to what can be cut off.
        let dot = s.about == "recording";
        self.dot.setHidden(!dot);
        self.wave.setHidden(!recording);
        let lead_w = fill(&self.lead, &lead, 1, 120.0).width;
        let tail_w = fill(&self.tail, &tail, 1, 200.0).width.max(if recording { 28.0 } else { 0.0 });
        let mut before = INSET;
        if dot {
            before += DOT + GAP;
        }
        if lead_w > 0.0 {
            before += lead_w + GAP;
        }
        let caret_w = if processing { 4.0 } else { 0.0 };
        let after = INSET + if tail_w > 0.0 { tail_w + GAP } else { 0.0 };
        let room = MAX_W - before - after - caret_w;
        self.title.setTextColor(Some(&colour(match s.phase {
            _ if problem => AMBER,
            "cancelled" | "idle" => FAINT,
            _ => WHITE,
        })));
        let title_size = fill(&self.title, &title, if problem { 2 } else { 1 }, room);
        let detail_size = fill(&self.detail, &detail, if s.phase == "notice" { 2 } else { 1 }, room);
        let body_w = if recording { WAVE_W } else { title_size.width.max(detail_size.width) + caret_w };
        let title_h = title_size.height.max(TEXT_H);
        let between = if detail.is_empty() { 0.0 } else { 1.0 };
        let text_h = title_h + between + detail_size.height;
        let strip_h = if recording { STRIP_H } else { (text_h + 18.0).max(STRIP_H) }.round();
        let strip_w = (before + body_w + after).ceil();

        // Place (AppKit counts from the bottom left).
        let mid = strip_h / 2.0;
        let line_y = |h: CGFloat| (mid - h / 2.0).round();
        let mut x = INSET;
        if dot {
            self.dot.setFrame(rect(x, line_y(DOT), DOT, DOT));
            x += DOT + GAP;
        }
        if lead_w > 0.0 {
            self.lead.setFrame(rect(x, line_y(TEXT_H), lead_w, TEXT_H));
            x += lead_w + GAP;
        }
        self.wave.setFrame(rect(x, line_y(WAVE_H), WAVE_W, WAVE_H));
        let top = mid + text_h / 2.0;
        self.title.setFrame(rect(x, (top - title_h).round(), title_size.width, title_h));
        self.detail.setFrame(rect(x, (top - text_h).round(), detail_size.width, detail_size.height.max(SMALL_H)));
        self.caret.setHidden(!processing);
        if processing {
            self.caret.setFrame(rect(x + title_size.width + 1.0, line_y(15.0), 2.0, 15.0));
            if self.caret.animationKeys().is_none() {
                blink(&self.caret);
            }
        } else {
            self.caret.removeAllAnimations();
        }
        self.tail.setFrame(rect(strip_w - INSET - tail_w, line_y(TEXT_H), tail_w, TEXT_H));

        let y = match self.position {
            OverlayPosition::Bottom => PAD,
            OverlayPosition::Top => PANEL_H - PAD - strip_h,
        };
        let frame = rect(((PANEL_W - strip_w) / 2.0).round(), y, strip_w, strip_h);
        if frame != self.frame {
            self.strip.setFrame(frame);
            self.frame = frame;
        }
        CATransaction::commit();
        self.panel.setIgnoresMouseEvents(s.act.is_none() || !self.visible);
        self.panel.invalidateShadow();
    }
}

/// "12,345"
fn thousands(n: usize) -> String {
    if n < 1000 {
        n.to_string()
    } else {
        format!("{},{:03}", thousands(n / 1000), n % 1000)
    }
}

/// "0:07"
fn length(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// Puts a picture of every state into a folder, without showing anything on the screen:
/// `OD_STRIPS=/some/folder cargo run`
#[cfg(debug_assertions)]
pub fn draw_every_state(dir: &std::path::Path) {
    use std::ffi::c_void;
    extern "C" {
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: *mut c_void, info: u32) -> *mut c_void;
        fn CGContextScaleCTM(c: *mut c_void, x: CGFloat, y: CGFloat);
    }
    let mtm = MainThreadMarker::new().expect("the main thread");
    objc2_app_kit::NSApplication::sharedApplication(mtm);
    let mut hud = Hud::new(mtm, OverlayPosition::Bottom);

    let state = |phase: &'static str, message: &str, more: &dyn Fn(&mut Status)| {
        let mut s = Status {
            phase,
            mode: Mode::Dictate,
            message: Some(message.into()),
            preview: None,
            session: 1,
            selection_chars: None,
            step: None,
            retryable: false,
            detail: None,
            about: "",
            act: None,
        };
        more(&mut s);
        s
    };
    let states = [
        ("listening", state("recording", "", &|_| {})),
        ("command", state("recording", "", &|s| s.mode = Mode::Command)),
        ("writing", state("processing", "Writing it down", &|_| {})),
        ("thinking", state("processing", "Thinking", &|s| s.selection_chars = Some(1240))),
        ("done", state("done", "Inserted", &|s| s.preview = Some("Hi Ines, thanks for coming by on Friday. The format for the import is attached; a file from the old system would do.".into()))),
        ("copied", state("done", "Copied to clipboard", &|s| s.preview = Some("Running ten minutes late, please start without me.".into()))),
        ("cancelled", state("cancelled", "Cancelled", &|_| {})),
        ("error", state("error", "OpenRouter didn’t answer in time.", &|s| s.retryable = true)),
        ("long-error", state("error", "The model “gpt-9” doesn’t exist, or your key may not use it. Choose another one in the settings, under Models, and try again.", &|_| {})),
        (
            "unpolished",
            state("notice", "Typed without cleaning it up", &|s| {
                s.about = "error";
                s.detail = Some(crate::chatgpt::Problem::UsageLimit.to_string());
            }),
        ),
        ("recording", state("notice", "Recording the meeting", &|s| s.about = "recording")),
        ("call", state("notice", "Are you in a call?", &|s| s.detail = Some("Click here to record it.".into()))),
    ];
    for (name, s) in states {
        hud.set_status(s);
        for i in 0..BARS {
            hud.push_level(((i as f32 * 0.7).sin() * (i as f32 * 0.21).cos()).abs() * 0.07);
        }
        if let Some(root) = hud.panel.contentView() {
            root.display();
        }
        CATransaction::flush();
        let (w, h) = ((hud.frame.size.width * 2.0) as usize, (hud.frame.size.height * 2.0) as usize);
        let mut pixels = vec![0u8; w * h * 4];
        // SAFETY: the buffer is as large as the context is told, and outlives it.
        unsafe {
            // 1: premultiplied, with alpha at the end.
            let c = CGBitmapContextCreate(pixels.as_mut_ptr().cast(), w, h, 8, w * 4, CGColorSpaceCreateDeviceRGB(), 1);
            CGContextScaleCTM(c, 2.0, 2.0);
            let layer = layer_of(&hud.strip);
            let _: () = msg_send![&layer, renderInContext: c];
        }
        let mut out = format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        out.extend(pixels);
        let file = dir.join(format!("{name}.pam"));
        std::fs::write(&file, out).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_numbers() {
        assert_eq!([0, 7, 61, 600].map(length), ["0:00", "0:07", "1:01", "10:00"]);
        assert_eq!([0, 999, 1240, 1_002_003].map(thousands), ["0", "999", "1,240", "1,002,003"]);
    }
}

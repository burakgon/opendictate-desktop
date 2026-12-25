//! The strip shown at the edge of the screen while listening and working, drawn with AppKit and
//! Core Animation. (On Linux and Windows it is a small web view: `src/components/Strip.tsx`.)
//!
//! It is a borderless, non-activating panel: it can never take keyboard focus (so pasted text
//! always lands in the app you are typing in), it floats above full-screen apps and on every
//! Space, survives "Hide OpenDictate" (⌘H), and costs no web view. The mouse goes through it,
//! unless there is something to click.
//!
//! It is made of the system's own glass, which takes on the colours of what is behind it. Before
//! macOS 26 the material of menus stands in for that.

use std::{
    cell::RefCell,
    ptr::{null, NonNull},
    sync::OnceLock,
    time::Instant,
};

use block2::RcBlock;
use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
    MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAppearanceCustomization, NSBackingStoreType, NSBezierPath, NSColor, NSEvent, NSFont,
    NSFontWeight, NSFontWeightRegular, NSFontWeightSemibold, NSGlassEffectView, NSImage, NSImageResizingMode, NSLineBreakMode, NSPanel, NSScreen,
    NSStatusWindowLevel, NSTextField, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath};
use objc2_foundation::{NSEdgeInsets, NSNumber, NSRunLoop, NSRunLoopCommonModes, NSString, NSTimer};
use objc2_quartz_core::{
    kCACornerCurveContinuous, kCALineCapRound, kCALineJoinRound, CABasicAnimation, CALayer, CAMediaTiming, CAShapeLayer, CATransaction,
};

use crate::{
    engine::{Act, Mode, Status},
    settings::OverlayPosition,
};

const PANEL_W: CGFloat = 460.0;
const PANEL_H: CGFloat = 156.0;
/// Room around the strip: for its shadow, and to come in from.
const PAD: CGFloat = 26.0;
const STRIP_H: CGFloat = 54.0;
const RADIUS: CGFloat = STRIP_H / 2.0;
const MAX_W: CGFloat = 408.0;
const INSET: CGFloat = 20.0;
const GAP: CGFloat = 12.0;
/// From one bar to the next, how thick each is, and how high the loudest.
const PITCH: CGFloat = 5.0;
const BAR: CGFloat = 3.0;
const WAVE_H: CGFloat = 30.0;
/// More bars than there is ever room for.
const BARS: usize = 60;
/// The text cursor the bars run into: its size, and how far it is from the end of the strip.
const BEAM: CGSize = CGSize { width: 8.0, height: 38.0 };
const BEAM_INSET: CGFloat = 21.0;
/// The sign of the user's voice: three bars, as in the window.
const MARK: CGFloat = 14.0;
const MARK_BARS: [CGFloat; 3] = [6.0, 14.0, 9.0];
const DOT: CGFloat = 9.0;
/// A button at the end.
const BUTTON_H: CGFloat = 36.0;
const BUTTON_INSET: CGFloat = 9.0;
const TEXT_H: CGFloat = 17.0;
/// Distance between the strip and the Dock / menu bar.
const EDGE_MARGIN: CGFloat = 26.0;
/// Seconds until everything has found its place.
const SETTLED: f64 = 0.75;

type Colour = (u8, u8, u8, CGFloat);
/// The user's voice and words, what matters less, silence, and the red of recording: on light and
/// on dark glass.
const INK: [Colour; 2] = [(29, 29, 31, 1.0), (255, 255, 255, 1.0)];
const INK_2: [Colour; 2] = [(80, 80, 85, 1.0), (210, 210, 215, 1.0)];
const QUIET: [Colour; 2] = [(0, 0, 0, 0.26), (255, 255, 255, 0.32)];
const RED: [Colour; 2] = [(232, 41, 31, 1.0), (255, 69, 58, 1.0)];
/// Glass alone turns grey above a window of the other kind, and nobody can read what is on it.
const TINT: [Colour; 2] = [(255, 255, 255, 0.5), (26, 26, 28, 0.55)];

fn colour((r, g, b, a): Colour) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(r as CGFloat / 255.0, g as CGFloat / 255.0, b as CGFloat / 255.0, a)
}

fn cg(c: Colour) -> Retained<CGColor> {
    colour(c).CGColor()
}

fn rect(x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

/// How far something is that set out `secs` ago: quick at first, a touch too far, and back.
fn glide(secs: f64) -> f64 {
    const PULL: f64 = 13.0;
    const DAMPING: f64 = 0.84;
    let sway = PULL * (1.0 - DAMPING * DAMPING).sqrt();
    let t = secs.max(0.0);
    1.0 - (-DAMPING * PULL * t).exp() * ((sway * t).cos() + DAMPING * PULL / sway * (sway * t).sin())
}

fn mix(from: CGFloat, to: CGFloat, part: f64) -> CGFloat {
    from + (to - from) * part
}

fn label(mtm: MainThreadMarker, size: CGFloat, weight: NSFontWeight) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
    l.setAlphaValue(0.0);
    l
}

/// Fills a label and returns how much room it wants, in at most `lines` lines of `max` points.
fn fill(l: &NSTextField, text: &str, lines: isize, max: CGFloat) -> CGSize {
    if text.is_empty() {
        return CGSize::new(0.0, 0.0);
    }
    l.setMaximumNumberOfLines(lines);
    l.setLineBreakMode(if lines > 1 { NSLineBreakMode::ByWordWrapping } else { NSLineBreakMode::ByTruncatingTail });
    if let Some(cell) = l.cell() {
        cell.setTruncatesLastVisibleLine(true);
    }
    l.setStringValue(&NSString::from_str(text));
    l.setPreferredMaxLayoutWidth(max);
    let s = l.fittingSize();
    CGSize::new(s.width.ceil().min(max), s.height.ceil())
}

fn layer_of(view: &NSView) -> Retained<CALayer> {
    view.setWantsLayer(true);
    view.layer().expect("layer-backed view")
}

/// A layer that only holds others, in `frame`.
fn group(on: &CALayer, frame: CGRect) -> Retained<CALayer> {
    let l = CALayer::layer();
    l.setFrame(frame);
    l.setOpacity(0.0);
    on.addSublayer(&l);
    l
}

/// The user's voice while it is being worked on: its three bars, up and down.
fn murmur(bars: &[Retained<CALayer>]) {
    for (i, bar) in bars.iter().enumerate() {
        let anim = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str("transform.scale.y")));
        let (from, to) = (NSNumber::new_f64(0.28), NSNumber::new_f64(1.0));
        let (from, to): (&AnyObject, &AnyObject) = (&from, &to);
        // SAFETY: numbers are what a scale is animated with.
        unsafe {
            anim.setFromValue(Some(from));
            anim.setToValue(Some(to));
        }
        anim.setDuration(0.5);
        anim.setAutoreverses(true);
        anim.setRepeatCount(f32::INFINITY);
        anim.setTimeOffset(i as f64 * 0.32);
        bar.addAnimation_forKey(&anim, Some(&NSString::from_str("murmur")));
    }
}

/// A tick that is being made.
fn draw_tick(tick: &CAShapeLayer) {
    let anim = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str("strokeEnd")));
    let from = NSNumber::new_f64(0.0);
    let from: &AnyObject = &from;
    // SAFETY: a number is what the end of a stroke is animated with.
    unsafe { anim.setFromValue(Some(from)) };
    anim.setDuration(0.35);
    tick.addAnimation_forKey(&anim, Some(&NSString::from_str("draw")));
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

        /// Glass turns dark above something dark. What is drawn on it goes along.
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // It also changes in the middle of what is done here, which then ends with painting.
            HUD.with(|h| {
                if let Ok(h) = h.try_borrow() {
                    if let Some(hud) = h.as_ref() {
                        hud.paint();
                    }
                }
            });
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

/// What the strip is made of.
enum Ground {
    Glass(Retained<NSGlassEffectView>),
    Frosted(Retained<NSVisualEffectView>),
}

impl Ground {
    fn new(mtm: MainThreadMarker, inside: &StripView) -> Self {
        let frame = inside.frame();
        // To see on a new Mac what the others show.
        let old = cfg!(debug_assertions) && std::env::var_os("OD_NO_GLASS").is_some();
        if AnyClass::get(c"NSGlassEffectView").is_some() && !old {
            let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), frame);
            glass.setCornerRadius(RADIUS);
            glass.setContentView(Some(inside));
            return Self::Glass(glass);
        }
        let view = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame);
        view.setMaterial(NSVisualEffectMaterial::Popover);
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        view.setState(NSVisualEffectState::Active);
        // Only an image can cut out what lies behind the window.
        let shape = RcBlock::new(|r: CGRect| {
            NSColor::blackColor().setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, RADIUS, RADIUS).fill();
            Bool::YES
        });
        let mask = NSImage::imageWithSize_flipped_drawingHandler(CGSize::new(STRIP_H + 1.0, STRIP_H + 1.0), false, &shape);
        mask.setCapInsets(NSEdgeInsets { top: RADIUS, left: RADIUS, bottom: RADIUS, right: RADIUS });
        mask.setResizingMode(NSImageResizingMode::Stretch);
        view.setMaskImage(Some(&mask));
        view.addSubview(inside);
        Self::Frosted(view)
    }

    fn view(&self) -> &NSView {
        match self {
            Self::Glass(v) => v,
            Self::Frosted(v) => v,
        }
    }
}

/// Everything there may be to see. What isn't, is transparent.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Lead,
    Wave,
    Beam,
    Mark,
    Tick,
    Dot,
    Title,
    Detail,
    Button,
}
const PARTS: [Part; 9] = [Part::Lead, Part::Wave, Part::Beam, Part::Mark, Part::Tick, Part::Dot, Part::Title, Part::Detail, Part::Button];

/// The size of the strip, and how far it is from its place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shape {
    w: CGFloat,
    h: CGFloat,
    away: CGFloat,
}

/// Where things are once the strip has its size.
#[derive(Clone, Copy, Default)]
struct Plan {
    /// Text starts here, or is in the middle.
    text: Option<CGFloat>,
    lead: CGSize,
    title: CGSize,
    detail: CGSize,
    button: CGFloat,
}

struct Hud {
    panel: Retained<NSPanel>,
    ground: Ground,
    inside: Retained<StripView>,
    /// The time, or "Command".
    lead: Retained<NSTextField>,
    /// What is heard, running into a text cursor.
    wave: Retained<CALayer>,
    bars: Vec<Retained<CALayer>>,
    beam: Retained<CALayer>,
    levels: [CGFloat; BARS],
    mark: Retained<CALayer>,
    mark_bars: Vec<Retained<CALayer>>,
    tick: Retained<CAShapeLayer>,
    /// A meeting is being recorded.
    dot: Retained<CALayer>,
    title: Retained<NSTextField>,
    detail: Retained<NSTextField>,
    /// "Try again". It is there to be seen: all of the strip can be clicked.
    button: Retained<CALayer>,
    button_text: Retained<NSTextField>,

    status: Option<Status>,
    session_started: Instant,
    session: u64,
    shown_secs: u64,
    visible: bool,
    /// Bumped on every show/hide so a fade-out that finishes late doesn't hide a newer strip.
    generation: u64,
    position: OverlayPosition,

    plan: Plan,
    parts: Vec<Part>,
    opacity: [f32; PARTS.len()],
    /// Where the strip comes from, where it is, and where it goes.
    from: Shape,
    now: Shape,
    to: Shape,
    /// When it set out, and when it was drawn last.
    since: Instant,
    drawn: Instant,
    clock: Option<Retained<NSTimer>>,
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
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setCanHide(false);
        panel.setBecomesKeyOnlyIfNeeded(true);
        // Above full-screen apps and the Dock. (Set last: `setFloatingPanel` would reset it.)
        panel.setLevel(NSStatusWindowLevel);
        panel.setExcludedFromWindowsMenu(true);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setAlphaValue(0.0);

        let root = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, PANEL_W, PANEL_H));
        panel.setContentView(Some(&root));
        let inside = StripView::new(mtm, rect(0.0, 0.0, STRIP_H, STRIP_H));
        let sheet = layer_of(&inside);
        sheet.setCornerRadius(RADIUS);
        // SAFETY: Core Animation constant.
        sheet.setCornerCurve(unsafe { kCACornerCurveContinuous });
        sheet.setMasksToBounds(true);
        let ground = Ground::new(mtm, &inside);
        root.addSubview(ground.view());
        // Glass has a shadow of its own.
        let glass = matches!(ground, Ground::Glass(_));
        panel.setHasShadow(!glass);
        sheet.setBorderWidth(if glass { 0.0 } else { 0.5 });

        let bar = |on: &CALayer, frame: CGRect, round: CGFloat| {
            let l = CALayer::layer();
            l.setFrame(frame);
            l.setCornerRadius(round);
            on.addSublayer(&l);
            l
        };
        let wave = group(&sheet, rect(0.0, 0.0, BARS as CGFloat * PITCH, WAVE_H));
        let bars = (0..BARS).map(|i| bar(&wave, rect(i as CGFloat * PITCH, 0.0, BAR, BAR), BAR / 2.0)).collect();
        let beam = group(&sheet, CGRect::new(CGPoint::ZERO, BEAM));
        for part in [
            rect((BEAM.width - 2.5) / 2.0, 0.0, 2.5, BEAM.height),
            rect(0.0, 0.0, BEAM.width, 2.5),
            rect(0.0, BEAM.height - 2.5, BEAM.width, 2.5),
        ] {
            bar(&beam, part, 1.0);
        }
        let mark = group(&sheet, rect(0.0, 0.0, MARK, MARK));
        let mark_bars = MARK_BARS.iter().enumerate().map(|(i, h)| bar(&mark, rect(i as CGFloat * 5.0, (MARK - h) / 2.0, 3.4, *h), 1.7)).collect();
        let dot = group(&sheet, rect(0.0, 0.0, DOT, DOT));
        dot.setCornerRadius(DOT / 2.0);
        let button = group(&sheet, rect(0.0, 0.0, BUTTON_H, BUTTON_H));
        button.setCornerRadius(BUTTON_H / 2.0);

        let tick = CAShapeLayer::new();
        tick.setFrame(rect(0.0, 0.0, 20.0, 20.0));
        tick.setOpacity(0.0);
        let path = CGMutablePath::new();
        // SAFETY: a path without a transformation.
        unsafe {
            CGMutablePath::move_to_point(Some(&path), null(), 4.9, 9.3);
            CGMutablePath::add_line_to_point(Some(&path), null(), 8.2, 6.0);
            CGMutablePath::add_line_to_point(Some(&path), null(), 15.1, 13.8);
        }
        tick.setPath(Some(&path));
        tick.setFillColor(None);
        tick.setLineWidth(2.3);
        // SAFETY: Core Animation constants.
        unsafe {
            tick.setLineCap(kCALineCapRound);
            tick.setLineJoin(kCALineJoinRound);
        }
        sheet.addSublayer(&tick);

        // SAFETY: AppKit font weight constants.
        let (regular, semibold) = unsafe { (NSFontWeightRegular, NSFontWeightSemibold) };
        let lead = label(mtm, 13.0, semibold);
        lead.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(13.0, semibold)));
        let title = label(mtm, 13.0, semibold);
        let detail = label(mtm, 12.0, regular);
        let button_text = label(mtm, 13.0, semibold);
        for l in [&lead, &title, &detail, &button_text] {
            inside.addSubview(l);
        }

        let hud = Hud {
            panel,
            ground,
            inside,
            lead,
            wave,
            bars,
            beam,
            levels: [0.0; BARS],
            mark,
            mark_bars,
            tick,
            dot,
            title,
            detail,
            button,
            button_text,
            status: None,
            session_started: Instant::now(),
            session: 0,
            shown_secs: u64::MAX,
            visible: false,
            generation: 0,
            position,
            plan: Plan::default(),
            parts: vec![],
            opacity: [0.0; PARTS.len()],
            from: Shape::default(),
            now: Shape::default(),
            to: Shape::default(),
            since: Instant::now(),
            drawn: Instant::now(),
            clock: None,
        };
        hud.paint();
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
            OverlayPosition::Bottom => vf.origin.y + EDGE_MARGIN - PAD,
            OverlayPosition::Top => vf.origin.y + vf.size.height - EDGE_MARGIN - PANEL_H + PAD,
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
            // It comes in from the edge, with everything in its place already.
            self.now = Shape { away: PAD, ..self.to };
            self.opacity = PARTS.map(|p| if self.parts.contains(&p) { 1.0 } else { 0.0 });
            self.set_out(self.to);
            self.draw();
            self.panel.orderFrontRegardless();
            // Nobody says so when it has become light or dark while the strip wasn't there.
            self.paint();
            self.fade(1.0, 0.14, || {});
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
        self.set_out(Shape { away: PAD, ..self.to });
        self.fade(0.0, 0.2, move || {
            HUD.with(|h| {
                if let Ok(mut h) = h.try_borrow_mut() {
                    if let Some(hud) = h.as_mut().filter(|hud| hud.generation == generation && !hud.visible) {
                        hud.panel.orderOut(None);
                        hud.mark_bars.iter().for_each(|b| b.removeAllAnimations());
                    }
                }
            });
        });
    }

    fn clicked(&mut self) -> Option<Act> {
        let act = self.status.as_mut()?.act.take()?;
        // The strip goes on to show how it is getting on.
        if act != Act::Retry {
            self.hide();
        }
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

    fn recording(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.phase == "recording")
    }

    fn push_level(&mut self, level: f32) {
        if !self.recording() {
            return;
        }
        self.levels.rotate_left(1);
        self.levels[BARS - 1] = ((level.max(0.0) as CGFloat).sqrt() * 3.2).min(1.0);
        self.draw_wave();
        if self.session_started.elapsed().as_secs() != self.shown_secs {
            self.layout();
        }
    }

    /// Which of two colours it is: 1 on dark glass.
    fn look(&self) -> usize {
        self.inside.effectiveAppearance().name().to_string().contains("Dark").into()
    }

    fn paint(&self) {
        let look = self.look();
        let (ink, red) = (cg(INK[look]), cg(RED[look]));
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let sheet = layer_of(&self.inside);
        sheet.setBackgroundColor(Some(&cg(TINT[look])));
        sheet.setBorderColor(Some(&cg((INK[look].0, INK[look].1, INK[look].2, 0.2))));
        for l in [&self.lead, &self.title] {
            l.setTextColor(Some(&colour(INK[look])));
        }
        self.detail.setTextColor(Some(&colour(INK_2[look])));
        self.button_text.setTextColor(Some(&colour(INK[1 - look])));
        self.mark_bars.iter().for_each(|b| b.setBackgroundColor(Some(&ink)));
        self.tick.setStrokeColor(Some(&ink));
        self.button.setBackgroundColor(Some(&ink));
        self.dot.setBackgroundColor(Some(&red));
        // SAFETY: only read, and there are no others.
        for part in unsafe { self.beam.sublayers() }.iter().flatten() {
            part.setBackgroundColor(Some(&red));
        }
        CATransaction::commit();
        self.draw_wave();
    }

    fn draw_wave(&self) {
        let look = self.look();
        let (ink, quiet) = (cg(INK[look]), cg(QUIET[look]));
        // Those that come in first are only just there.
        let first = BARS - self.room_for_bars();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for (i, (bar, v)) in self.bars.iter().zip(self.levels).enumerate() {
            let heard = v > 0.04;
            let h = if heard { (v * WAVE_H).max(BAR) } else { BAR };
            bar.setFrame(rect(i as CGFloat * PITCH, (WAVE_H - h) / 2.0, BAR, h));
            bar.setBackgroundColor(Some(if heard { &ink } else { &quiet }));
            bar.setOpacity(if i < first { 0.0 } else { (0.1 + (i - first) as f32 / 9.0).min(1.0) });
        }
        CATransaction::commit();
    }

    /// How many bars there are between what is in front of them and the text cursor.
    fn room_for_bars(&self) -> usize {
        let room = self.to.w - INSET - self.plan.lead.width - GAP - BEAM_INSET - BEAM.width - 8.0;
        ((room / PITCH) as usize).min(BARS)
    }

    /// Fills in what the current status has to say, and gives the strip its size.
    fn layout(&mut self) {
        let Some(s) = self.status.clone() else { return };
        let command = matches!(s.mode, Mode::Command | Mode::Action);
        let line = |t: &Option<String>| t.as_deref().unwrap_or_default().replace('\n', " ");
        let (mut lead, mut title, mut detail, mut button) = (String::new(), String::new(), String::new(), "");
        let mut parts = Vec::new();
        match s.phase {
            "recording" => {
                self.shown_secs = self.session_started.elapsed().as_secs();
                lead = if command { "Command".into() } else { length(self.shown_secs) };
                parts.extend([Part::Lead, Part::Wave, Part::Beam]);
            }
            "processing" => parts.push(Part::Mark),
            // Text that has arrived needs no words. Text that is only on the clipboard does.
            "done" if s.message.as_deref().is_none_or(|m| m == "Inserted") => parts.push(Part::Tick),
            "done" if s.message.as_deref() == Some("Copied to clipboard") => title = "Copied, ready to paste".into(),
            "error" => {
                title = s.message.as_deref().unwrap_or("That didn’t work.").to_string();
                if s.act == Some(Act::Retry) {
                    detail = "Your recording was kept.".into();
                    button = "Try again";
                    parts.push(Part::Button);
                }
            }
            "notice" => (title, detail) = (line(&s.message), line(&s.detail)),
            _ => title = s.message.as_deref().unwrap_or("Cancelled").to_string(),
        }

        // Something in front of the words?
        let mut text = INSET;
        if s.about == "recording" {
            parts.push(Part::Dot);
            text += DOT + GAP;
        } else if s.about == "done" {
            parts.push(Part::Mark);
            text += MARK + GAP;
        }
        self.plan.button = fill(&self.button_text, button, 1, 120.0).width;
        let after = if button.is_empty() { INSET } else { GAP + 30.0 + self.plan.button + BUTTON_INSET };
        let room = MAX_W - text - after;
        let wordy = s.phase == "error" || s.about == "error";
        self.plan.lead = fill(&self.lead, &lead, 1, 120.0);
        if command && s.phase == "recording" {
            self.plan.lead.width += 1.0;
        } else {
            // Below ten minutes, the time always takes the same room.
            self.plan.lead.width = self.plan.lead.width.max(28.0);
        }
        self.plan.title = fill(&self.title, &title, if wordy { 3 } else { 1 }, room);
        self.plan.detail = fill(&self.detail, &detail, if wordy { 3 } else { 2 }, room);
        if !title.is_empty() {
            parts.push(Part::Title);
        }
        if !detail.is_empty() {
            parts.push(Part::Detail);
        }
        let words = self.plan.title.width.max(self.plan.detail.width);
        self.plan.text = (text > INSET || !detail.is_empty()).then_some(text);
        let height = (self.plan.title.height + self.plan.detail.height + 22.0).max(STRIP_H).round();
        let (w, h) = match s.phase {
            "recording" if command => (336.0, STRIP_H),
            "recording" => (292.0, STRIP_H),
            "processing" => (92.0, STRIP_H),
            _ if parts == [Part::Tick] => (STRIP_H, STRIP_H),
            _ => ((text + words + after + 2.0).ceil(), height),
        };

        if parts.contains(&Part::Tick) && !self.parts.contains(&Part::Tick) {
            draw_tick(&self.tick);
        }
        self.mark_bars.iter().for_each(|b| b.removeAllAnimations());
        if s.phase == "processing" {
            murmur(&self.mark_bars);
        }
        self.parts = parts;
        let to = Shape { w, h, away: if self.visible { 0.0 } else { self.to.away } };
        if to != self.to || self.now != to {
            self.set_out(to);
        }
        self.draw_wave();
        self.wake();
        self.panel.setIgnoresMouseEvents(s.act.is_none() || !self.visible);
    }

    /// From where the strip is now, to another size or place.
    fn set_out(&mut self, to: Shape) {
        if self.now.w == 0.0 {
            self.now = to;
        }
        (self.from, self.to) = (self.now, to);
        (self.since, self.drawn) = (Instant::now(), Instant::now());
        self.wake();
    }

    /// Draws every step of the way, until there is nothing left to move.
    fn wake(&mut self) {
        if self.clock.is_some() {
            return;
        }
        let step = RcBlock::new(|_: NonNull<NSTimer>| {
            HUD.with(|h| {
                if let Ok(mut h) = h.try_borrow_mut() {
                    h.as_mut().map(Hud::step);
                }
            });
        });
        // SAFETY: the block stays on the main thread, as everything here does.
        let clock = unsafe {
            let clock = NSTimer::timerWithTimeInterval_repeats_block(1.0 / 120.0, true, &step);
            // Also while a menu is open.
            NSRunLoop::mainRunLoop().addTimer_forMode(&clock, NSRunLoopCommonModes);
            clock
        };
        self.drawn = Instant::now();
        self.clock = Some(clock);
    }

    fn step(&mut self) {
        let part = self.since.elapsed().as_secs_f64();
        let there = part >= SETTLED;
        let p = if there { 1.0 } else { glide(part) };
        self.now = Shape { w: mix(self.from.w, self.to.w, p), h: mix(self.from.h, self.to.h, p), away: mix(self.from.away, self.to.away, p.min(1.0)) };
        // What goes makes way for what comes.
        let secs = self.drawn.elapsed().as_secs_f32().min(0.05);
        self.drawn = Instant::now();
        let mut calm = true;
        for (i, part) in PARTS.iter().enumerate() {
            let o = &mut self.opacity[i];
            let shown = self.parts.contains(part);
            let to = if shown { 1.0 } else { 0.0 };
            if *o != to {
                calm = false;
                *o = if shown { (*o + secs / 0.2).min(1.0) } else { (*o - secs / 0.1).max(0.0) };
            }
        }
        self.draw();
        if there && calm {
            if let Some(clock) = self.clock.take() {
                clock.invalidate();
            }
        }
    }

    /// Everything where it belongs at this moment. AppKit counts from the bottom left.
    fn draw(&self) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let Shape { w, h, away } = self.now;
        let y = match self.position {
            OverlayPosition::Bottom => PAD - away,
            OverlayPosition::Top => PANEL_H - PAD - h + away,
        };
        let ground = self.ground.view();
        ground.setFrame(rect((PANEL_W - w) / 2.0, y, w, h));
        self.inside.setFrame(ground.bounds());

        let mid = h / 2.0;
        let middle = |size: CGSize| rect((w - size.width) / 2.0, mid - size.height / 2.0, size.width, size.height);
        self.lead.setFrame(rect(INSET, (mid - TEXT_H / 2.0).round(), self.plan.lead.width, TEXT_H));
        let beam = w - BEAM_INSET - BEAM.width;
        self.beam.setFrame(rect(beam, mid - BEAM.height / 2.0, BEAM.width, BEAM.height));
        let bars = BARS as CGFloat * PITCH;
        self.wave.setFrame(rect(beam - 8.0 - bars + (PITCH - BAR), mid - WAVE_H / 2.0, bars, WAVE_H));
        self.tick.setFrame(middle(CGSize::new(20.0, 20.0)));
        self.dot.setFrame(rect(INSET, mid - DOT / 2.0, DOT, DOT));
        let mut mark = middle(CGSize::new(MARK, MARK));
        if self.parts.contains(&Part::Title) {
            mark.origin.x = INSET;
        }
        self.mark.setFrame(mark);
        let Plan { text, title, detail, .. } = self.plan;
        let top = mid + (title.height + detail.height) / 2.0;
        let x = |size: CGSize| text.unwrap_or((w - size.width) / 2.0);
        self.title.setFrame(rect(x(title), top - title.height, title.width, title.height));
        self.detail.setFrame(rect(x(detail), top - title.height - detail.height, detail.width, detail.height));
        let button = rect(w - BUTTON_INSET - self.plan.button - 30.0, mid - BUTTON_H / 2.0, self.plan.button + 30.0, BUTTON_H);
        self.button.setFrame(button);
        self.button_text.setFrame(rect(button.origin.x + 15.0, (mid - TEXT_H / 2.0).round(), self.plan.button, TEXT_H));

        for (part, o) in PARTS.iter().zip(self.opacity) {
            match part {
                Part::Lead => self.lead.setAlphaValue(o.into()),
                Part::Title => self.title.setAlphaValue(o.into()),
                Part::Detail => self.detail.setAlphaValue(o.into()),
                Part::Wave => self.wave.setOpacity(o),
                Part::Beam => self.beam.setOpacity(o),
                Part::Mark => self.mark.setOpacity(o),
                Part::Tick => self.tick.setOpacity(o),
                Part::Dot => self.dot.setOpacity(o),
                Part::Button => {
                    self.button.setOpacity(o);
                    self.button_text.setAlphaValue(o.into());
                }
            }
        }
        CATransaction::commit();
        if matches!(self.ground, Ground::Frosted(_)) {
            self.panel.invalidateShadow();
        }
    }
}

/// "0:07"
fn length(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// Puts a picture of every state into a folder, light and dark. The strip is really on the screen
/// for that, behind all windows: nothing else shows what glass looks like. It needs something to
/// shine through: `OD_BEHIND`, a picture of 460 by 156 points.
/// `OD_STRIPS=/some/folder OD_BEHIND=/some/picture.png cargo run`
#[cfg(debug_assertions)]
pub fn draw_every_state(dir: &std::path::Path) {
    use objc2::AnyThread;
    use objc2_app_kit::{
        NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSApplicationActivationPolicy, NSImageView, NSNormalWindowLevel,
        NSWindowOrderingMode,
    };
    use objc2_foundation::NSDate;

    let mtm = MainThreadMarker::new().expect("the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let wait = |secs: f64| NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(secs));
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
        ("thinking", state("processing", "Thinking", &|_| {})),
        ("done", state("done", "Inserted", &|_| {})),
        ("copied", state("done", "Copied to clipboard", &|_| {})),
        ("cancelled", state("cancelled", "Cancelled", &|_| {})),
        ("error", state("error", "OpenRouter didn’t answer in time.", &|s| s.act = Some(Act::Retry))),
        ("long-error", state("error", "The model “gpt-9” doesn’t exist, or your key may not use it. Choose another one in the settings, under Models, and try again.", &|_| {})),
        (
            "unpolished",
            state("notice", "Typed without cleaning it up", &|s| {
                s.about = "error";
                s.detail = Some(crate::chatgpt::Problem::UsageLimit.to_string());
            }),
        ),
        ("recording", state("notice", "Recording the meeting", &|s| s.about = "recording")),
        (
            "ready",
            state("notice", "The summary is ready", &|s| {
                s.about = "done";
                s.detail = Some("Outage, Pro price, support hire, Lisbon".into());
            }),
        ),
        ("call", state("notice", "Are you in a call?", &|s| s.detail = Some("Click here to record it.".into()))),
    ];
    let hud = Hud::new(mtm, OverlayPosition::Bottom);
    let behind = std::env::var("OD_BEHIND").ok().and_then(|p| NSImage::initWithContentsOfFile(NSImage::alloc(), &NSString::from_str(&p)));
    if let (Some(picture), Some(root)) = (behind, hud.panel.contentView()) {
        let view = NSImageView::imageViewWithImage(&picture, mtm);
        view.setFrame(root.bounds());
        root.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, None);
        if let Ground::Frosted(v) = &hud.ground {
            v.setBlendingMode(NSVisualEffectBlendingMode::WithinWindow);
        }
    }
    HUD.with(|h| *h.borrow_mut() = Some(hud));
    // SAFETY: AppKit constants.
    for (look, name) in unsafe { [("light", NSAppearanceNameAqua), ("dark", NSAppearanceNameDarkAqua)] } {
        app.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
        for (name, s) in &states {
            let mut number = 0;
            HUD.with(|h| {
                let mut h = h.borrow_mut();
                let hud = h.as_mut().expect("just made");
                hud.set_status(s.clone());
                hud.session_started = Instant::now() - std::time::Duration::from_secs(7);
                for i in 0..BARS {
                    hud.push_level(((i as f32 * 0.7).sin() * (i as f32 * 0.21).cos()).abs() * 0.07);
                }
                hud.show(OverlayPosition::Bottom);
                hud.panel.setLevel(NSNormalWindowLevel);
                hud.panel.orderBack(None);
                number = hud.panel.windowNumber();
            });
            wait(SETTLED + 0.1);
            let file = dir.join(format!("{name}-{look}.png"));
            let shot = std::process::Command::new("/usr/sbin/screencapture").args(["-x", "-o", &format!("-l{number}")]).arg(&file).status();
            assert!(shot.is_ok_and(|s| s.success()), "{}", file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_time() {
        assert_eq!([0, 7, 61, 600].map(length), ["0:00", "0:07", "1:01", "10:00"]);
    }

    #[test]
    fn everything_finds_its_place() {
        assert_eq!(glide(0.0), 0.0);
        let way: Vec<f64> = (0..=75).map(|i| glide(f64::from(i) / 100.0)).collect();
        assert!(way.iter().all(|p| (0.0..1.03).contains(p)), "{way:?}");
        assert!((glide(SETTLED) - 1.0).abs() < 0.004, "{}", glide(SETTLED));
    }
}

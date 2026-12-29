//! Pictures of the strip in every state, to look at: `OD_STRIPS=/some/folder cargo run`. With
//! `OD_FILM=typed` it is every picture of one of them, sixty a second. The voice in them is made
//! up, or the one in `OPENDICTATE_TEST_AUDIO`.

use std::path::Path;

use objc2::AnyThread;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImageAlphaInfo};
use objc2_foundation::NSDictionary;

use super::*;
use crate::{
    ear::Hearing,
    engine::Mode,
    words::{said, typed, Word},
};

/// `OD_LANDS=x,y,w,h;…`: where the text is on the screen, for trying out the flight without an app
/// that tells.
pub fn landing() -> Option<Vec<CGRect>> {
    let lines = std::env::var("OD_LANDS").ok()?;
    let number = |n: &str| n.trim().parse::<CGFloat>().ok();
    Some(lines.split(';').filter_map(|l| l.split(',').map(number).collect::<Option<Vec<_>>>().filter(|l| l.len() == 4).map(|l| rect(l[0], l[1], l[2], l[3]))).collect()).filter(|l: &Vec<_>| !l.is_empty())
}

const EACH: f32 = 1.0 / 60.0;
const RAW: &str = "um so let’s meet on thursday no wait friday at ten and bring the numbers";
const CLEAN: &str = "Let’s meet on Friday at ten, and bring the numbers.";
const LONG: &str = "so the pro price is what people ask about most and I think we should answer that on the page itself not in an email the page has \
    to say what it costs before anybody has to look for it and maya can write that part until thursday then we go through it together";
const LONG_CLEAN: &str = "The Pro price is what people ask about most, and I think we should answer that on the page itself, not in an email. The page has \
    to say what it costs before anybody has to look for it. Maya can write that part until Thursday. Then we go through it together.";

fn status(phase: &'static str, message: &str, more: impl FnOnce(&mut Status)) -> Status {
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
        hint: None,
        words: vec![],
        live: None,
    };
    more(&mut s);
    s
}

fn step(name: &'static str, mode: Mode, words: Vec<Word>) -> Status {
    status("processing", "", |s| (s.step, s.mode, s.words) = (Some(name), mode, words))
}

fn notice(about: &'static str, text: &str, detail: &str, act: Option<Act>) -> Status {
    status("notice", text, |s| (s.about, s.detail, s.act) = (about, (!detail.is_empty()).then(|| detail.into()), act))
}

/// What happens when, and when pictures are taken.
struct Take {
    name: &'static str,
    tells: Vec<(f32, Status)>,
    /// From when to when the mouse is on it, and where.
    mouse: Option<(f32, f32, CGFloat)>,
    /// Until when somebody speaks.
    talks: f32,
    shots: Vec<f32>,
    /// Without the light, and with less motion.
    plain: bool,
    calm: bool,
}

fn takes() -> Vec<Take> {
    let records = |mode, hint: Option<&str>| status("recording", "Listening", |s| (s.mode, s.hint) = (mode, hint.map(Into::into)));
    let open = || Some(Act::Show("models".into()));
    let take = |name, tells, talks, shots: &[f32]| Take { name, tells, mouse: None, talks, shots: shots.to_vec(), plain: false, calm: false };
    let told = |name, s| take(name, vec![(0.0, s)], 0.0, &[1.2]);
    let words = || typed(RAW, CLEAN);
    // What a command does, and whether something is selected.
    let does = |name, mode, selected, words| {
        let mut s = step(name, mode, said(words));
        s.selection_chars = selected;
        s
    };
    let long = |text: &str, again: usize| (0..again).map(|_| text).collect::<Vec<_>>().join(" ");
    let mut all = vec![
        take(
            "typed",
            vec![
                (0.0, records(Mode::Dictate, None)),
                (4.0, step("transcribing", Mode::Dictate, vec![])),
                (4.7, step("polishing", Mode::Dictate, said(RAW))),
                (6.0, step("inserting", Mode::Dictate, words())),
                (6.02, status("done", "Inserted", |_| {})),
            ],
            4.0,
            &[0.1, 0.25, 0.6, 1.2, 2.0, 3.0, 4.0, 4.2, 4.5, 4.8, 5.0, 5.3, 6.0, 6.15, 6.3, 6.4, 6.5, 6.6, 6.7, 7.0, 7.3, 7.5],
        ),
        take(
            "quick",
            vec![
                (0.0, records(Mode::Dictate, None)),
                (2.5, step("transcribing", Mode::Dictate, vec![])),
                (2.8, step("inserting", Mode::Dictate, said("See you on Friday."))),
                (2.82, status("done", "Inserted", |_| {})),
            ],
            2.5,
            &[2.5, 2.7, 2.9, 3.1, 3.3, 3.5, 3.7, 3.9, 4.1, 4.5, 4.9],
        ),
        // The key is held, so it is a command.
        take(
            "command",
            vec![
                (0.0, records(Mode::Pending, None)),
                (0.35, records(Mode::Command, None)),
                (2.9, step("transcribing", Mode::Command, vec![])),
                (3.5, does("thinking", Mode::Command, None, "make this shorter and more friendly")),
                (3.6, does("thinking", Mode::Command, Some(214), "make this shorter and more friendly")),
                (5.8, does("inserting", Mode::Command, None, "make this shorter and more friendly")),
                (5.82, status("done", "Inserted", |s| s.mode = Mode::Command)),
            ],
            2.9,
            &[0.3, 0.4, 0.45, 0.5, 0.55, 0.62, 0.7, 0.9, 1.3, 2.0, 2.8, 3.2, 3.6, 3.8, 4.1, 4.6, 5.2, 5.7, 5.9, 6.0, 6.1, 6.4, 6.6],
        ),
        take(
            "writes",
            vec![
                (0.0, records(Mode::Command, Some("Tap right ⌥ when you’re done"))),
                (4.0, step("transcribing", Mode::Command, vec![])),
                (4.6, does("thinking", Mode::Command, Some(0), "write a short answer that says thank you and that we will be there on friday at ten with the numbers for the first quarter")),
                (8.0, does("inserting", Mode::Command, None, "")),
                (8.02, status("done", "Inserted", |s| s.mode = Mode::Command)),
            ],
            3.0,
            &[0.6, 1.2, 2.9, 3.9, 4.3, 5.0, 5.6, 6.6, 7.9, 8.1, 8.2, 8.3, 8.6, 9.0],
        ),
        take(
            "action",
            vec![
                (0.0, does("thinking", Mode::Action, None, "Fix grammar")),
                (2.0, does("inserting", Mode::Action, None, "Fix grammar")),
                (2.02, status("done", "Inserted", |s| s.mode = Mode::Action)),
            ],
            0.0,
            &[0.2, 0.5, 1.0, 1.8, 2.2, 2.6],
        ),
        take(
            "long",
            vec![
                (0.0, records(Mode::Dictate, None)),
                (3.0, step("transcribing", Mode::Dictate, vec![])),
                (3.7, step("polishing", Mode::Dictate, said(LONG))),
                (6.6, step("inserting", Mode::Dictate, typed(LONG, LONG_CLEAN))),
                (6.62, status("done", "Inserted", |_| {})),
            ],
            3.0,
            &[3.6, 4.1, 4.2, 4.3, 4.5, 5.0, 5.6, 6.5, 6.7, 6.8, 6.9, 7.0, 7.1, 7.2, 7.5],
        ),
        take(
            "longest",
            vec![
                (0.0, records(Mode::Dictate, None)),
                (3.0, step("transcribing", Mode::Dictate, vec![])),
                (3.7, step("polishing", Mode::Dictate, said(&long(LONG, 4)))),
                (9.0, step("inserting", Mode::Dictate, typed(&long(LONG, 4), &long(LONG_CLEAN, 4)))),
                (9.02, status("done", "Inserted", |_| {})),
            ],
            3.0,
            &[4.5, 5.5, 6.5, 7.5, 8.9, 9.1, 9.2, 9.3, 9.5],
        ),
        // It is there at once, so nobody has to read it here.
        take(
            "long-quick",
            vec![
                (0.0, records(Mode::Dictate, None)),
                (3.0, step("transcribing", Mode::Dictate, vec![])),
                (3.7, step("inserting", Mode::Dictate, said(LONG))),
                (3.72, status("done", "Inserted", |_| {})),
            ],
            3.0,
            &[3.6, 3.75, 3.85, 3.95, 4.05, 4.3, 4.6],
        ),
        take("hint", vec![(0.0, records(Mode::Dictate, Some("Tap right ⌘ when you’re done")))], 0.0, &[0.4, 1.2, 1.7, 2.2, 3.5]),
        take("copied", vec![(0.0, step("transcribing", Mode::Dictate, vec![])), (0.5, step("inserting", Mode::Dictate, said("See you on Friday."))), (0.52, status("done", "Copied to clipboard", |_| {}))], 0.0, &[2.5, 3.4]),
        told("cancelled", status("cancelled", "Cancelled", |_| {})),
        told("nothing", status("cancelled", "No speech detected", |_| {})),
        told("error", status("error", "OpenRouter didn’t answer in time.", |s| s.act = Some(Act::Retry))),
        told("long-error", status("error", "The model “gpt-9” doesn’t exist, or your key may not use it. Choose another one in OpenDictate, and then try again.", |s| s.act = Some(Act::Retry))),
        told("unpolished", notice("error", "Typed without cleaning it up", &crate::chatgpt::Problem::UsageLimit.to_string(), open())),
        told("recording", notice("recording", "Recording", "Let everyone know.", open())),
        told("recorded", notice("done", "Meeting recorded", "The summary follows in a moment.", None)),
        told("ready", notice("done", "The summary is ready", "Outage, Pro price, support hire, Lisbon", open())),
        told("trouble", notice("error", "The meeting needs you", "The disk is full. Make some room, then open the meeting to go on.", open())),
        told("call", notice("done", "Record this call?", "OpenDictate can take notes.", Some(Act::RecordCall))),
        told("playing", notice("done", "Keep videos out of your text?", "macOS asks you to allow it.", Some(Act::HearPlaying))),
    ];
    let mut over = take("cancel", vec![(0.0, records(Mode::Dictate, None))], 9.0, &[1.5, 2.2, 3.0]);
    over.mouse = Some((2.0, 9.0, 40.0));
    all.push(over);
    let mut over = told("call-over", notice("done", "Record this call?", "OpenDictate can take notes.", Some(Act::RecordCall)));
    over.mouse = Some((0.5, 9.0, 250.0));
    all.push(over);
    // The words while somebody still speaks: one after the other, from `from` on.
    let understood = |mode, hint: Option<&str>, text: &str, from: f32| {
        let words: Vec<String> = text.split_whitespace().map(Into::into).collect();
        let mut tells = vec![(0.0, records(mode, hint))];
        for i in 1..=words.len() {
            let mut live = words[..i].to_vec();
            // Now and then the last one is only half of a word yet, and a moment later all of it.
            if let Some(half) = live.last_mut().filter(|w| w.chars().count() > 5) {
                *half = half.chars().take(4).collect();
                tells.push((from + (i as f32 - 0.5) * 0.33, status("recording", "Listening", |s| (s.mode, s.live) = (mode, Some(live)))));
            }
            tells.push((from + i as f32 * 0.33, status("recording", "Listening", |s| (s.mode, s.live) = (mode, Some(words[..i].to_vec())))));
        }
        tells
    };
    let ends = |mut tells: Vec<(f32, Status)>, at: f32, text: &str| {
        tells.extend([(at, step("transcribing", Mode::Dictate, vec![])), (at + 0.7, step("inserting", Mode::Dictate, said(text))), (at + 0.72, status("done", "Inserted", |_| {}))]);
        // Some words are understood too late.
        tells.sort_by(|a, b| a.0.total_cmp(&b.0));
        tells
    };
    let hint = Some("Tap right ⌘ when you’re done");
    let short = "um see you on friday at ten";
    all.push(take("live", ends(understood(Mode::Dictate, None, short, 0.8), 3.6, short), 3.6, &[0.9, 1.15, 1.2, 1.25, 1.3, 1.6, 2.2, 3.0, 3.5, 3.65, 3.7, 3.8, 4.2, 4.8, 5.2]));
    all.push(take("live-long", ends(understood(Mode::Dictate, None, &LONG[..190], 0.8), 14.0, ""), 14.0, &[2.0, 3.0, 4.0, 4.5, 5.0, 7.0, 7.1, 7.2, 10.0, 13.9, 14.05, 14.1, 14.4]));
    let mut pause = understood(Mode::Dictate, hint, short, 0.8);
    pause.push((8.0, status("recording", "Listening", |s| s.live = Some(format!("{short} or").split(' ').map(Into::into).collect()))));
    all.push(take("live-pause", pause, 3.2, &[3.2, 5.0, 5.9, 6.0, 6.3, 7.0]));
    all.push(take("live-command", understood(Mode::Command, None, "make this shorter and more friendly", 1.0), 4.0, &[0.8, 1.6, 2.4, 3.9]));
    // Read from right to left, so the voice runs the other way.
    let hebrew = "אז בוא ניפגש ביום שישי בשעה עשר ותביא את המספרים של הרבעון הראשון כדי שנוכל לעבור עליהם יחד";
    all.push(take("live-left", ends(understood(Mode::Dictate, None, hebrew, 0.8), 8.0, hebrew), 8.0, &[1.1, 1.2, 1.25, 1.3, 1.4, 1.6, 2.5, 4.0, 7.9, 8.1, 8.5, 8.8, 9.0, 9.2, 9.6]));
    let mut over = take("live-cancel", understood(Mode::Dictate, None, &LONG[..120], 0.8), 9.0, &[4.0, 4.6, 5.5]);
    over.mouse = Some((4.1, 5.0, 40.0));
    all.push(over);
    let mut plain = take("live-plain", ends(understood(Mode::Dictate, None, &LONG[..120], 0.8), 8.0, ""), 8.0, &[0.7, 1.2, 1.4, 2.0, 3.0, 6.0, 7.9, 8.1, 8.4]);
    plain.plain = true;
    all.push(plain);
    let mut calm = take("live-calm", understood(Mode::Dictate, None, &LONG[..120], 0.8), 8.0, &[1.15, 1.25, 1.4, 3.0, 6.0, 6.1]);
    calm.calm = true;
    all.push(calm);
    all
}

/// Somebody who says a few words, and draws breath.
fn murmur(t: f32) -> Heard {
    let phrase = (t * 0.9).sin() * 0.5 + 0.5;
    let word = ((t * 7.3).sin() * (t * 3.1 + 1.0).sin()).abs();
    let level = if (t * 0.55).fract() > 0.86 { 0.0 } else { word.powf(0.7) * (0.45 + 0.55 * phrase) };
    Heard { level, hiss: if (t * 4.1).sin() > 0.82 { 0.7 } else { 0.05 } }
}

/// What is heard in a file, sixty times a second.
fn file(path: &Path) -> Option<Vec<Heard>> {
    let mut wav = hound::WavReader::open(path).ok()?;
    let spec = wav.spec();
    let mono: Vec<f32> = wav.samples::<i16>().step_by(spec.channels.into()).filter_map(Result::ok).map(|s| f32::from(s) / 32768.0).collect();
    let ear = Arc::new(Ear::default());
    let mut hearing = Hearing::new(ear.clone(), spec.sample_rate);
    let mut reader = Reader { ear, at: 0.0 };
    Some(mono.chunks((spec.sample_rate / 60) as usize).map(|part| (hearing.push(part), reader.next(EACH)).1).collect())
}

fn save(layer: &CALayer, size: CGSize, scale: CGFloat, ground: Option<u8>, to: &Path) {
    let (w, h) = ((size.width * scale) as usize, (size.height * scale) as usize);
    // SAFETY: the context makes room for itself.
    unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB));
        let context = CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, 0, space.as_deref(), CGImageAlphaInfo::PremultipliedLast.0).expect("room for a picture");
        if let Some(white) = ground {
            CGContext::set_fill_color_with_color(Some(&context), Some(&grey(white, 1.0).CGColor()));
            CGContext::fill_rect(Some(&context), rect(0.0, 0.0, w as CGFloat, h as CGFloat));
        }
        CGContext::scale_ctm(Some(&context), scale, scale);
        layer.renderInContext(&context);
        let image = CGBitmapContextCreateImage(Some(&context)).expect("a picture");
        let png = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image).representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new());
        std::fs::write(to, png.expect("a PNG file").to_vec()).expect("a folder to write to");
    }
}

pub fn draw_every_state(dir: &Path) {
    let mtm = MainThreadMarker::new().expect("the main thread");
    env_logger::init();
    let film = std::env::var("OD_FILM").ok();
    let voice = std::env::var_os("OPENDICTATE_TEST_AUDIO").and_then(|p| file(p.as_ref()));
    let ground = std::env::var("OD_GROUND").ok().and_then(|g| g.parse().ok());
    std::fs::create_dir_all(dir).expect("a folder");
    let top = std::env::var_os("OD_TOP").is_some();
    for take in takes().iter().filter(|t| film.as_ref().is_none_or(|f| f == t.name)) {
        let light = Light::new().expect("a graphics card");
        let canvas = light.picture();
        let mut hud = Hud::new(mtm, if top { OverlayPosition::Top } else { OverlayPosition::Bottom }, Arc::default());
        if take.plain {
            hud.story.plain = true;
        } else {
            hud.enlighten(light, canvas);
        }
        hud.day = ground.is_some_and(|g: u8| g > 128);
        let root = hud.view.layer().expect("a layer");
        let (mut tells, mut shots) = (take.tells.iter().peekable(), take.shots.iter().peekable());
        let end = take.shots.last().copied().unwrap_or(1.0);
        for i in 0..=(end / EACH).round() as usize {
            let t = i as f32 * EACH;
            while let Some((_, s)) = tells.next_if(|(at, _)| *at <= t) {
                hud.tell(s);
                hud.story.voice.calm |= take.calm;
            }
            hud.over = take.mouse.filter(|(from, to, _)| (*from..*to).contains(&t)).map(|m| m.2);
            let heard = if t < take.talks { voice.as_ref().map_or_else(|| murmur(t), |v| v.get(i).copied().unwrap_or_default()) } else { Heard::default() };
            hud.advance(EACH, heard);
            let shot = shots.next_if(|at| **at <= t + EACH / 2.0).is_some();
            if shot || film.is_some() {
                let name = if film.is_some() { format!("{}-{i:04}.png", take.name) } else { format!("{}-{:03}.png", take.name, (t * 100.0).round() as u32) };
                save(&root, PANEL, 2.0, ground, &dir.join(name));
            }
        }
    }
    if film.is_none_or(|f| f == "flight") {
        flight(dir, ground);
    }
}

/// How the threads reach a text of three lines.
fn flight(dir: &Path, ground: Option<u8>) {
    let mut light = Light::new().expect("a graphics card");
    let size = CGSize::new(900.0, 560.0);
    let line = |x: f32, y: f32, w: f32| Rect { x, y, w, h: 19.0 };
    let day = ground.is_some_and(|g| g > 128);
    let near = if day { DAY } else { NIGHT };
    let mut way = Flight::new(vec![line(220.0, 150.0, 560.0), line(140.0, 174.0, 640.0), line(140.0, 198.0, 260.0)], 900.0, near, FAR);
    let mut canvas = light.picture();
    canvas.fit(size, 2.0);
    let root = CALayer::layer();
    root.setBounds(CGRect::new(CGPoint::ZERO, size));
    canvas.layer.setFrame(CGRect::new(CGPoint::ZERO, size));
    root.addSublayer(&canvas.layer);
    let mut i = 0;
    while way.step(EACH, (470.0, 510.0)) {
        light.threads(&canvas, &way.knots, &way.strips);
        save(&root, size, 1.0, ground, &dir.join(format!("flight-{i:04}.png")));
        i += 1;
    }
}

//! What was understood so far, while somebody still speaks. The newest word is always beside the
//! voice, the others move on until they are gone at the far end.
//!
//! `Live` in src/strip/strip.ts is the same for Windows and Linux. Whoever changes one changes both.

use objc2::rc::Retained;
use objc2_app_kit::NSFont;
use objc2_core_foundation::{CGAffineTransform, CGFloat, CGPoint};
use objc2_quartz_core::CALayer;

use super::{grey, group, rect, text, voice::Spring, INSET};
use crate::words::runs_left;

/// So much is left for the voice beside them, and so long a silence is until the hint takes their
/// place.
pub const VOICE: f32 = 84.0;
pub const RESTS: f32 = 2.6;
/// What stands around them besides: the inset, and some room before the voice.
pub const AROUND: f32 = 34.0;
/// Where there is no light, there is no voice to leave room for.
pub const PLAIN: f32 = 14.0;
const SPACE: CGFloat = 4.5;
const LINE: CGFloat = 18.0;
/// Over how many points they go into the dark at the far end.
const DUSK: usize = 46;
/// Seconds until a word has settled, until it is bright, and until all of them have come or gone.
const SETTLES: f32 = 0.34;
const BRIGHTENS: f32 = 0.4;
const FADES: f32 = 0.12;
/// #a8a8a8 is that much of #f4f4f4 on the glass.
const GREY: f32 = 0.665;
/// If something early changes, it is looked for in the words that are seen, and that many before.
const BEFORE: usize = 40;

/// `cubic-bezier()` in CSS.
fn curve(x: f32, [x1, y1, x2, y2]: [f32; 4]) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let at = |a: f32, b: f32, t: f32| 3.0 * a * t * (1.0 - t).powi(2) + 3.0 * b * t * t * (1.0 - t) + t.powi(3);
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..18 {
        let mid = (low + high) / 2.0;
        if at(x1, x2, mid) < x { low = mid } else { high = mid }
    }
    at(y1, y2, low)
}
const SOON: [f32; 4] = [0.2, 0.9, 0.25, 1.0];
const EASE: [f32; 4] = [0.25, 0.1, 0.25, 1.0];

/// Whether they are read from right to left. `None`: there is no letter yet that tells.
pub fn leftward(all: &[String]) -> Option<bool> {
    all.iter().flat_map(|w| w.chars()).find(|c| c.is_alphabetic()).map(runs_left)
}

/// Which words are the same in both, as pairs in their order. If it is ambiguous, those that are
/// closest to the beginning count, or to the end.
fn same(old: &[String], new: &[String], from_end: bool) -> Vec<(usize, usize)> {
    let (n, m) = (old.len(), new.len());
    let (a, b) = (|i: usize| &old[if from_end { n - 1 - i } else { i }], |j: usize| &new[if from_end { m - 1 - j } else { j }]);
    let mut most = vec![0u16; (n + 1) * (m + 1)];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            most[i * (m + 1) + j] = if a(i) == b(j) { most[(i + 1) * (m + 1) + j + 1] + 1 } else { most[(i + 1) * (m + 1) + j].max(most[i * (m + 1) + j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < n && j < m {
        if a(i) == b(j) {
            out.push(if from_end { (n - 1 - i, m - 1 - j) } else { (i, j) });
            (i, j) = (i + 1, j + 1);
        } else if most[(i + 1) * (m + 1) + j] >= most[i * (m + 1) + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    if from_end {
        out.reverse();
    }
    out
}

/// Which of the words that are kept, `old[first..]`, are used again for `new`: where in `new` it is
/// worth looking, and from there on the place of each among those that are kept. A word that has become
/// another one stays where it is.
fn again(old: &[String], first: usize, new: &[String]) -> (usize, Vec<Option<usize>>) {
    let common = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    // Mostly only the end changes. Otherwise it is not known how many words there are before these.
    let known = common >= first;
    let (from, skip) = if known { (first, common - first) } else { (new.len().saturating_sub(old.len() - first + BEFORE), 0) };
    let (a, b) = (&old[first + skip..], &new[from + skip..]);
    let mut out: Vec<Option<usize>> = (0..skip).map(Some).collect();
    out.resize(new.len() - from, None);
    let mut last = (0, 0);
    for (i, j) in same(a, b, !known).into_iter().chain([(a.len(), b.len())]) {
        let (x, y) = (i - last.0, j - last.1);
        for k in 0..x.min(y) {
            // Before the first that is the same, nobody knows where they began.
            let (i, j) = if last == (0, 0) && !known { (i - 1 - k, j - 1 - k) } else { (last.0 + k, last.1 + k) };
            out[skip + j] = Some(skip + i);
        }
        if j < b.len() && i < a.len() {
            out[skip + j] = Some(skip + i);
        }
        last = (i + 1, j + 1);
    }
    (from, out)
}

/// What they are written with.
pub struct Pen<'a> {
    pub font: &'a NSFont,
    pub scale: CGFloat,
}

/// The pictures of a word that is seen.
struct Drawn {
    all: Retained<CALayer>,
    sharp: Retained<CALayer>,
    /// While it comes out of the voice.
    haze: Option<Retained<CALayer>>,
}

struct One {
    text: String,
    /// How wide it is, and with the space after it.
    ink: CGFloat,
    wide: CGFloat,
    drawn: Option<Drawn>,
    /// Seconds since it came, and since there is another after it.
    age: f32,
    since: f32,
}

impl One {
    fn new(text: &str, pen: &Pen) -> Self {
        let mut one = Self { text: String::new(), ink: 0.0, wide: 0.0, drawn: None, age: SETTLES, since: BRIGHTENS };
        one.write(text, pen);
        one
    }

    fn write(&mut self, text: &str, pen: &Pen) {
        if self.text == text {
            return;
        }
        self.text = text.into();
        // Whole pixels, so that they are sharp when they stand still.
        self.ink = (text::wide(text, pen.font) * pen.scale).ceil() / pen.scale;
        self.wide = self.ink + (SPACE * pen.scale).round() / pen.scale;
        self.wipe();
    }

    fn wipe(&mut self) {
        if let Some(d) = self.drawn.take() {
            d.all.removeFromSuperlayer();
        }
    }

    /// `x` is where it begins, `turned` that it comes from the left.
    fn put(&mut self, on: &CALayer, x: CGFloat, mid: CGFloat, turned: bool, calm: bool, pen: &Pen) {
        let (text, ink) = (&self.text, self.ink);
        let comes = self.age < SETTLES && !calm;
        let d = self.drawn.get_or_insert_with(|| {
            let all = group(on);
            all.setBounds(rect(0.0, 0.0, ink, LINE));
            let sharp = group(&all);
            let look = text::Look { font: pen.font, colour: &grey(244, 1.0), line: LINE, lines: 1, wide: ink + 40.0 };
            if let Some((image, size)) = text::picture(text, &look, pen.scale) {
                // SAFETY: an image is what a layer shows.
                unsafe { sharp.setContents(Some((*image).as_ref())) };
                sharp.setContentsScale(pen.scale);
                sharp.setFrame(rect(0.0, 0.0, size.width, size.height));
            }
            let haze = comes.then(|| text::haze(text, pen.font, 244, LINE)).flatten().map(|(image, size)| {
                let haze = group(&all);
                // SAFETY: as above.
                unsafe { haze.setContents(Some((*image).as_ref())) };
                haze.setFrame(rect((ink - size.width) / 2.0, (LINE - size.height) / 2.0, size.width, size.height));
                haze
            });
            Drawn { all, sharp, haze }
        });
        // It comes out of the voice: threads that draw together into letters.
        let k = if calm { 1.0 } else { curve(self.age / SETTLES, SOON) };
        let seen = curve(self.age / SETTLES / 0.6, SOON);
        d.all.setOpacity(seen * (GREY + (1.0 - GREY) * curve(self.since / BRIGHTENS, EASE)));
        d.sharp.setOpacity(if d.haze.is_some() { k } else { 1.0 });
        if let Some(haze) = &d.haze {
            haze.setOpacity(1.0 - k);
        }
        if !comes {
            if let Some(haze) = d.haze.take() {
                haze.removeFromSuperlayer();
                d.sharp.setOpacity(1.0);
            }
        }
        let k = CGFloat::from(k);
        let (side, away) = if turned { (0.0, -16.0) } else { (1.0, 16.0) };
        d.all.setAnchorPoint(CGPoint::new(side, 0.5));
        d.all.setPosition(CGPoint::new(x + ink * side, mid));
        d.all.setAffineTransform(CGAffineTransform { a: 1.5 - 0.5 * k, b: 0.0, c: 0.0, d: 0.35 + 0.65 * k, tx: away * (1.0 - k), ty: 0.0 });
    }
}

/// Where they are right now.
pub struct Place {
    /// How wide the strip is, and how much of it is theirs.
    pub strip: CGFloat,
    pub wide: f32,
    pub mid: CGFloat,
    /// The voice is at their left.
    pub turned: bool,
    pub calm: bool,
}

pub struct Live {
    layer: Retained<CALayer>,
    dusk: Retained<CALayer>,
    /// All that was understood, and the last of them, as far as they are seen.
    all: Vec<String>,
    ones: Vec<One>,
    /// Where the last of them ends. Counted from there, nobody has to know how long all of it is.
    end: Spring,
    /// So many points of them are needed at least.
    reach: f32,
    seen: f32,
}

impl Live {
    pub fn new(on: &CALayer) -> Self {
        let layer = group(on);
        layer.setMasksToBounds(true);
        layer.setOpacity(0.0);
        let dusk = CALayer::layer();
        if let Some(image) = text::dusk(DUSK) {
            // SAFETY: an image is what a layer shows.
            unsafe { dusk.setContents(Some((*image).as_ref())) };
        }
        // Only its last pixel becomes wider.
        let all = (DUSK + 2) as CGFloat;
        dusk.setContentsCenter(rect((all - 1.0) / all, 0.0, 1.0 / all, 1.0));
        Self { layer, dusk, all: vec![], ones: vec![], end: Spring::new(0.0, 150.0, 1.0), reach: 0.0, seen: 0.0 }
    }

    pub fn some(&self) -> bool {
        !self.all.is_empty()
    }

    /// Whether anything of them is seen.
    pub fn seen(&self) -> bool {
        self.seen > 0.0
    }

    /// How long all of it is, or at least as long as there is room for.
    pub fn long(&self) -> f32 {
        self.ones.iter().map(|o| o.wide).sum::<CGFloat>() as f32
    }

    pub fn clear(&mut self) {
        self.wipe();
        self.all.clear();
        self.end.jump(0.0);
        self.seen = 0.0;
        self.layer.setOpacity(0.0);
    }

    /// They are written anew, as on another screen.
    pub fn wipe(&mut self) {
        for mut one in self.ones.drain(..) {
            one.wipe();
        }
    }

    /// `room` is what they can have at most.
    pub fn set(&mut self, new: &[String], room: f32, pen: &Pen) {
        if new.is_empty() {
            return self.clear();
        }
        if self.all == new {
            return;
        }
        let first = self.all.len() - self.ones.len();
        let (from, which) = again(&self.all, first, new);
        let begins = self.end.x - self.long();
        // Where each of them was.
        let mut at = f64::from(begins);
        let mut old: Vec<_> = self.ones.drain(..).map(|o| { let x = at; at += o.wide; Some((o, x)) }).collect();
        let last = which.iter().rposition(Option::is_some);
        // The first that stays holds its place, and those after it follow.
        let mut holds = None;
        for (j, i) in which.iter().enumerate() {
            let text = &new[from + j];
            let one = match i.and_then(|i| old[i].take()) {
                Some((mut one, x)) => {
                    holds = holds.or(Some(x));
                    one.write(text, pen);
                    one
                }
                None if holds.is_none() && last.is_some() => continue,
                None => One { age: if last.is_none_or(|l| j > l) { 0.0 } else { SETTLES }, ..One::new(text, pen) },
            };
            self.ones.push(one);
        }
        for (one, _) in old.iter_mut().flatten() {
            one.wipe();
        }
        // It can still turn out to be another. The one before it is certain now.
        let n = self.ones.len();
        for (i, one) in self.ones.iter_mut().enumerate() {
            one.since = if i + 1 == n { 0.0 } else { one.since };
        }
        self.all = new.to_vec();
        self.reach = self.reach.max(room);
        if holds.is_none() {
            // All of them are new, and only the end of them is ever seen.
            let mut long = 0.0;
            let keep = self.ones.iter().rev().take_while(|o| { let more = long <= f64::from(self.reach); long += o.wide; more }).count();
            self.ones.drain(..n - keep);
        }
        self.end.x = holds.unwrap_or(0.0) as f32 + self.long();
    }

    /// As many as there is room for, and no more.
    fn fill(&mut self, pen: &Pen) {
        let mut long = f64::from(self.long());
        let mut first = self.all.len() - self.ones.len();
        let mut before = vec![];
        while first > 0 && long < f64::from(self.reach) {
            first -= 1;
            let one = One::new(&self.all[first], pen);
            long += one.wide;
            before.push(one);
        }
        if !before.is_empty() {
            before.reverse();
            if self.ones.is_empty() {
                if let Some(last) = before.last_mut() {
                    last.since = 0.0;
                }
            }
            self.ones.splice(0..0, before);
        }
        let gone = self.ones.iter().take_while(|o| { long -= o.wide; long > f64::from(self.reach) }).count();
        for mut one in self.ones.drain(..gone) {
            one.wipe();
        }
    }

    pub fn step(&mut self, dt: f32, shown: bool, room: f32, p: &Place, pen: &Pen) {
        self.seen = if shown { (self.seen + dt / FADES).min(1.0) } else { (self.seen - dt / FADES).max(0.0) };
        self.layer.setOpacity(self.seen);
        if !self.some() {
            return;
        }
        let wide = p.wide.max(0.0);
        self.reach = self.end.x.max(wide).max(room) + 1.0;
        self.fill(pen);
        let long = self.long();
        self.end.to = long.min(wide);
        if p.calm {
            self.end.jump(self.end.to);
        }
        let end = CGFloat::from(self.end.step(dt));
        let (w, h) = (CGFloat::from(wide), p.mid * 2.0);
        self.layer.setFrame(rect(if p.turned { p.strip - INSET - w } else { INSET }, 0.0, w, h));
        let more = self.end.x - long < -2.0;
        if more {
            self.dusk.setAffineTransform(CGAffineTransform { a: if p.turned { -1.0 } else { 1.0 }, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 });
            self.dusk.setBounds(rect(0.0, 0.0, w, h));
            self.dusk.setPosition(CGPoint::new(w / 2.0, p.mid));
        }
        // SAFETY: it is nobody else's mask, and on no layer itself.
        unsafe { self.layer.setMask(more.then_some(&*self.dusk)) };
        let mut x = end;
        let n = self.ones.len();
        for (i, one) in self.ones.iter_mut().enumerate().rev() {
            x -= one.wide;
            one.age += dt;
            if i + 1 < n {
                one.since += dt;
            }
            if x + one.ink < 0.0 || x > w + 16.0 {
                one.wipe();
            } else {
                one.put(&self.layer, if p.turned { w - x - one.ink } else { x }, p.mid, p.turned, p.calm, pen);
            }
        }
    }

    /// How many words have pictures.
    #[cfg(test)]
    fn drawn(&self) -> usize {
        self.ones.iter().filter(|o| o.drawn.is_some()).count()
    }
}

/// How wide the strip has to be for them, and how much of it they get when it is `strip` wide. `max`
/// is all it can have, `voice` what is left for the voice, `end` how much the moon needs.
pub fn need(long: f32, max: f32, voice: f32, end: f32) -> f32 {
    let words = long.min(room(max, voice, end));
    ((words + AROUND + voice + if words < long { 0.0 } else { 22.0 } + end) / 2.0).ceil() * 2.0
}
pub fn room(max: f32, voice: f32, end: f32) -> f32 {
    max - AROUND - voice - end
}
pub fn share(long: f32, strip: f32, max: f32, voice: f32, end: f32) -> f32 {
    strip - AROUND - end - voice * if long > room(max, voice, end) - 14.0 { 0.95 } else { 0.5 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(Into::into).collect()
    }
    struct Shown {
        live: Live,
        font: Retained<NSFont>,
    }
    impl Shown {
        fn new() -> Self {
            Self { live: Live::new(&CALayer::layer()), font: NSFont::systemFontOfSize_weight(14.0, 0.11) }
        }
        fn set(&mut self, text: &str) {
            self.live.set(&words(text), 386.0, &Pen { font: &self.font, scale: 2.0 });
        }
        fn run(&mut self, secs: f32, shown: bool) {
            for _ in 0..(secs / DT) as usize {
                let place = Place { strip: 560.0, wide: 390.0, mid: 28.0, turned: false, calm: false };
                self.live.step(DT, shown, 386.0, &place, &Pen { font: &self.font, scale: 2.0 });
            }
        }
        /// Where a word begins.
        fn at(&self, word: &str) -> f64 {
            let mut x = f64::from(self.live.end.x);
            for o in self.live.ones.iter().rev() {
                x -= o.wide;
                if o.text == word {
                    return x;
                }
            }
            panic!("no {word}");
        }
        fn age(&self, word: &str) -> f32 {
            self.live.ones.iter().find(|o| o.text == word).expect("a word").age
        }
    }

    #[test]
    fn what_stays_is_used_again() {
        let again = |old: &str, first, new: &str| again(&words(old), first, &words(new));
        assert_eq!(again("", 0, "um so"), (0, vec![None, None]));
        assert_eq!(again("um so", 0, "um so let’s"), (0, vec![Some(0), Some(1), None]));
        // The last one was only half of a word.
        assert_eq!(again("on thurs", 0, "on thursday at"), (0, vec![Some(0), Some(1), None]));
        assert_eq!(again("on the third", 0, "on third"), (0, vec![Some(0), Some(2)]));
        assert_eq!(again("the", 0, "the the"), (0, vec![Some(0), None]));
        // What is kept begins later, and nothing before it has changed.
        assert_eq!(again("a b c d", 2, "a b c d e"), (2, vec![Some(0), Some(1), None]));
        // It has, and there is one more now: the same words are found again, although "the" is there twice.
        assert_eq!(again("so the cat", 1, "no the dog and the cat sat"), (0, vec![None, None, None, None, Some(0), Some(1), None]));
        assert_eq!(again("a b c", 0, ""), (0, vec![]));
    }

    #[test]
    fn a_new_word_comes_out_of_the_voice_and_the_others_stay() {
        let mut s = Shown::new();
        s.set("see you on thurs");
        assert_eq!((s.at("see"), s.age("thurs")), (0.0, 0.0));
        s.run(1.0, true);
        let on = s.at("on");
        s.set("see you on Friday at");
        assert!((s.at("on") - on).abs() < 0.01 && s.age("on") > 0.9);
        // It has only become another one.
        assert!(s.age("Friday") > 0.9 && s.age("at") == 0.0);
        s.run(DT * 1.5, true);
        assert_eq!(s.live.ones.iter().map(|o| o.since == 0.0).collect::<Vec<_>>(), [false, false, false, false, true]);
    }

    #[test]
    fn a_long_talk_is_as_little_work_as_a_short_one() {
        let mut s = Shown::new();
        let all: Vec<String> = (0..4000).map(|i| format!("word{i}")).collect();
        s.set(&all[..3990].join(" "));
        for i in 3990..=4000 {
            s.set(&all[..i].join(" "));
            s.run(0.33, true);
            assert!(s.live.ones.len() < 14 && s.live.drawn() < 12, "{} {}", s.live.ones.len(), s.live.drawn());
        }
        s.run(1.5, true);
        assert!((s.live.end.x - 390.0).abs() < 0.1);
        // Nobody sees it when something changes that is long gone.
        let was = s.at("word3998");
        let mut other = all.clone();
        other.splice(5..6, ["two".into(), "words".into()]);
        s.set(&other.join(" "));
        assert!((s.at("word3998") - was).abs() < 0.01 && s.age("word3999") > 0.5);
        // And some are taken back: those before them are there again.
        s.set(&other[..3996].join(" "));
        s.run(1.5, true);
        assert!((s.live.end.x - 390.0).abs() < 0.1 && s.live.long() >= 390.0);
    }

    #[test]
    fn they_leave_when_nobody_listens() {
        let mut s = Shown::new();
        s.set("see you");
        s.run(0.5, true);
        assert!(s.live.seen());
        s.run(0.2, false);
        assert!(!s.live.seen() && s.live.some());
        s.live.set(&[], 386.0, &Pen { font: &s.font, scale: 2.0 });
        assert!(!s.live.some() && s.live.drawn() == 0);
    }

    #[test]
    fn the_strip_grows_with_them() {
        let sizes = |long| (need(long, 560.0, VOICE, 56.0), need(long, 560.0, VOICE, 56.0).min(560.0));
        assert_eq!(sizes(100.0).0, 296.0);
        assert_eq!(sizes(2000.0).0, 560.0);
        // All of them have room until there is none, and the voice keeps its own.
        for long in 1..600 {
            let long = long as f32;
            let wide = share(long, sizes(long).1, 560.0, VOICE, 56.0);
            assert!(wide >= long.min(386.0), "{long}: {wide}");
            assert!(long < 386.0 || wide < 391.0, "{long}: {wide}");
        }
    }

    #[test]
    fn it_is_known_where_they_begin_to_be_read() {
        assert_eq!(leftward(&words("12 , so")), Some(false));
        assert_eq!(leftward(&words("12 שלום Lisbon")), Some(true));
        assert_eq!(leftward(&words("12 …")), None);
    }

    #[test]
    fn curves_are_those_of_the_other_strip() {
        assert_eq!((curve(0.0, SOON), curve(1.0, SOON)), (0.0, 1.0));
        assert!((curve(0.5, EASE) - 0.8024).abs() < 0.001);
        assert!((0..100).all(|i| curve(i as f32 / 100.0, SOON) <= curve((i + 1) as f32 / 100.0, SOON)));
    }
}

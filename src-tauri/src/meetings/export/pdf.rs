//! A meeting on paper. The text stays text: it can be selected, searched and read aloud, in every
//! language this computer has a font for.

use std::{borrow::Cow, collections::HashMap, num::NonZeroU16, ops::Range};

use anyhow::{anyhow, bail, Result};
use chrono::{Datelike, Timelike};
use icu_provider::{DataError, DataErrorKind, DataMarker, DataProvider, DataRequest, DataResponse};
use icu_segmenter::provider::{Baked, SegmenterDictionaryAutoV2, SegmenterDictionaryExtendedV2};
use krilla::{
    color::luma,
    destination::XyzDestination,
    geom::{Path, PathBuilder, Point},
    metadata::{DateTime, Metadata, TextDirection},
    num::NormalizedF32,
    outline::{Outline, OutlineNode},
    page::PageSettings,
    paint::{Fill, LineCap, LineJoin, Stroke},
    surface::Surface,
    tagging::{Artifact, ArtifactType, ContentTag, Identifier, ListNumbering, SpanTag, Tag, TagGroup, TagTree},
    text::{Font, GlyphId, KrillaGlyph},
    Document,
};
use parley::{
    fontique::GenericFamily, Alignment, BaseDirection, FontContext, FontFamily, FontFamilyName, FontFeatures, FontWeight, Layout, LayoutContext, LineHeight,
    OverflowWrap, StyleProperty,
};

use super::{reads_from_right, spaceless, Block, Pages};

/// Points, as everything here.
const A4: (f32, f32) = (595.28, 841.89);
const LETTER: (f32, f32) = (612.0, 792.0);
const SIDE: f32 = 74.0;
const TOP: f32 = 72.0;
const BOTTOM: f32 = 76.0;

/// How a text looks: size, height of a line, how light its grey is, and whether it is bold.
#[derive(Clone, Copy)]
struct Look(f32, f32, u8, bool);
const TITLE: Look = Look(21.0, 27.0, 0x11, true);
const HEADING: Look = Look(12.5, 17.0, 0x11, true);
const TEXT: Look = Look(10.5, 15.75, 0x22, false);
const QUIET: Look = Look(9.0, 13.0, 0x73, false);
const SMALL: Look = Look(8.5, 13.0, 0x73, false);

/// The first ones that are there are taken: on a Mac, on Windows, on Linux. What they don't have
/// comes from whatever the system has for that writing.
const FONTS: [&str; 3] = ["Helvetica Neue", "Segoe UI", "Noto Sans"];
const SYMBOLS: [&str; 7] = ["Apple Symbols", "Menlo", "STIX Two Math", "Segoe UI Symbol", "Cambria Math", "Noto Sans Symbols", "Noto Sans Symbols 2"];

/// The same character looks different in Japan, Korea, China and Taiwan.
fn eastern(pages: &Pages) -> (&'static str, &'static [&'static str]) {
    let text = |b: &Block| match b {
        Block::Title(t) | Block::Heading(t) | Block::Text(t) | Block::Quiet(t) => t.clone(),
        Block::Items(items) => items.concat(),
        Block::Tasks(tasks) => tasks.iter().map(|t| t.text.as_str()).collect(),
        Block::Speech(s) => s.text.clone(),
    };
    let (mut kana, mut hangul, mut han) = (0, 0, 0);
    for c in pages.blocks.iter().flat_map(|b| text(b).chars().collect::<Vec<_>>()) {
        match c {
            '\u{3040}'..='\u{30FF}' => kana += 1,
            '\u{AC00}'..='\u{D7A3}' => hangul += 1,
            c if spaceless(c) => han += 1,
            _ => {}
        }
    }
    match pages.language.as_deref() {
        // Japanese is never without them, and a Chinese meeting may have a name with them in it.
        _ if kana * 10 > han => ("ja", &["Hiragino Sans", "Yu Gothic", "Meiryo", "Noto Sans CJK JP", "Noto Sans JP"]),
        _ if hangul > han => ("ko", &["Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans CJK KR", "Noto Sans KR"]),
        Some("zh-TW" | "zh-HK" | "zh-Hant") => ("zh-Hant", &["PingFang TC", "Heiti TC", "Microsoft JhengHei", "Noto Sans CJK TC", "Noto Sans TC"]),
        _ => ("zh-Hans", &["PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans CJK SC", "Noto Sans SC"]),
    }
}

/// Where words end in Thai, Lao, Khmer and Burmese. The lists for Chinese and Japanese are large,
/// and lines don't need them.
struct Words;

impl DataProvider<SegmenterDictionaryExtendedV2> for Words {
    fn load(&self, req: DataRequest) -> Result<DataResponse<SegmenterDictionaryExtendedV2>, DataError> {
        DataProvider::<SegmenterDictionaryExtendedV2>::load(&Baked, req)
    }
}

impl DataProvider<SegmenterDictionaryAutoV2> for Words {
    fn load(&self, req: DataRequest) -> Result<DataResponse<SegmenterDictionaryAutoV2>, DataError> {
        Err(DataErrorKind::IdentifierNotFound.with_req(SegmenterDictionaryAutoV2::INFO, req))
    }
}

/// Text in its lines, and where they begin.
struct Set {
    text: String,
    layout: Layout<u8>,
    x: f32,
}

enum Mark {
    None,
    /// A time, or the dot of a list.
    Text(Box<Set>),
    /// A box to tick, and where it begins.
    Tick(bool, f32),
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Title,
    Heading,
    Text,
    Item,
}

/// A paragraph.
struct Piece {
    kind: Kind,
    /// The room above it, unless it is the first on a page.
    before: f32,
    mark: Mark,
    set: Set,
}

/// Some lines of a piece on a page.
struct Shown {
    piece: usize,
    lines: Range<usize>,
    y: f32,
}

struct Setter {
    fonts: FontContext,
    layouts: LayoutContext<u8>,
    families: Vec<FontFamilyName<'static>>,
    language: Option<parley::fontique::Language>,
}

impl Setter {
    fn new(pages: &Pages) -> Self {
        let (language, eastern) = eastern(pages);
        let named = |names: &'static [&'static str]| names.iter().map(|n| FontFamilyName::named(n));
        let families = named(&FONTS).chain([FontFamilyName::Generic(GenericFamily::SansSerif)]).chain(named(eastern)).chain(named(&SYMBOLS)).collect();
        Self { fonts: FontContext::new(), layouts: LayoutContext::new(), families, language: parley::fontique::Language::parse(language).ok() }
    }

    /// `looks` are parts of the text that differ.
    fn set(&mut self, text: String, look: Look, looks: &[(Range<usize>, Look)], (x, width): (f32, f32), rtl: bool, align: Alignment) -> Set {
        let mut b = self.layouts.ranged_builder(&mut self.fonts, &text, 1.0, false);
        b.set_base_direction(if rtl { BaseDirection::Rtl } else { BaseDirection::Ltr });
        if text.contains(|c| matches!(c, '\u{E00}'..='\u{EFF}' | '\u{1000}'..='\u{109F}' | '\u{1780}'..='\u{17FF}')) {
            b.set_dictionary_provider(Some(&Words));
        }
        let weight = |bold| StyleProperty::FontWeight(if bold { FontWeight::BOLD } else { FontWeight::NORMAL });
        b.push_default(StyleProperty::FontFamily(FontFamily::List(Cow::Borrowed(&self.families))));
        b.push_default(StyleProperty::Locale(self.language));
        b.push_default(StyleProperty::LineHeight(LineHeight::Absolute(look.1)));
        b.push_default(StyleProperty::OverflowWrap(OverflowWrap::BreakWord));
        // Times stand below each other.
        b.push_default(StyleProperty::FontFeatures(FontFeatures::from("\"tnum\"")));
        b.push_default(StyleProperty::FontSize(look.0));
        b.push_default(StyleProperty::Brush(look.2));
        b.push_default(weight(look.3));
        for (range, look) in looks {
            b.push(StyleProperty::FontSize(look.0), range.clone());
            b.push(StyleProperty::Brush(look.2), range.clone());
            b.push(weight(look.3), range.clone());
        }
        let mut layout = b.build(&text);
        layout.set_alignment(align, Default::default());
        layout.break_all_lines(Some(width));
        Set { text, layout, x }
    }
}

pub fn write(pages: &Pages) -> Result<Vec<u8>> {
    let mut setter = Setter::new(pages);
    compose(pages, &mut setter)
}

fn compose(pages: &Pages, setter: &mut Setter) -> Result<Vec<u8>> {
    let (w, h) = if pages.letter { LETTER } else { A4 };
    let pieces = pieces(pages, setter, w - 2.0 * SIDE);
    if !pieces.iter().any(|p| p.set.layout.lines().any(|l| l.runs().next().is_some())) {
        bail!("There is no font on this computer that a PDF could be written with.");
    }
    let sheets = arrange(&pieces, h - TOP - BOTTOM);

    let mut document = Document::new();
    let mut fonts = Fonts::default();
    let mut tags: Vec<(Option<Identifier>, Vec<Identifier>)> = pieces.iter().map(|_| (None, vec![])).collect();
    let mut outline = Outline::new();
    for (n, sheet) in sheets.iter().enumerate() {
        let mut page = document.start_page_with(PageSettings::from_wh(w, h).ok_or_else(|| anyhow!("no such page"))?);
        let mut surface = page.surface();
        for s in sheet {
            let piece = &pieces[s.piece];
            let y = TOP + s.y;
            if s.lines.start == 0 {
                if piece.kind == Kind::Heading && sheets.len() > 1 {
                    outline.push_child(OutlineNode::new(piece.set.text.clone(), XyzDestination::new(n, Point::from_xy(0.0, (y - 12.0).max(0.0)))));
                }
                let base = y + piece.set.layout.first_baseline().unwrap_or_default();
                match &piece.mark {
                    Mark::None => {}
                    Mark::Text(mark) => {
                        tags[s.piece].0 = Some(surface.start_tagged(ContentTag::Other));
                        fonts.draw(&mut surface, mark, 0..1, base - mark.layout.first_baseline().unwrap_or_default());
                        surface.end_tagged();
                    }
                    Mark::Tick(done, x) => {
                        let said = if *done { "☑" } else { "☐" };
                        tags[s.piece].0 = Some(surface.start_tagged(ContentTag::Span(SpanTag::empty().with_alt_text(Some(said)))));
                        draw_box(&mut surface, *done, SIDE + x, base);
                        surface.end_tagged();
                    }
                }
            }
            tags[s.piece].1.push(surface.start_tagged(ContentTag::Other));
            fonts.draw(&mut surface, &piece.set, s.lines.clone(), y);
            surface.end_tagged();
        }
        if sheets.len() > 1 {
            let number = setter.set(format!("{} / {}", n + 1, sheets.len()), SMALL, &[], (0.0, w - 2.0 * SIDE), false, Alignment::Center);
            surface.start_tagged(ContentTag::Artifact(Artifact::with_kind(ArtifactType::PageNumber)));
            fonts.draw(&mut surface, &number, 0..1, h - 46.0);
            surface.end_tagged();
        }
        surface.finish();
        page.finish();
    }
    document.set_outline(outline);
    document.set_tag_tree(tree(&pieces, tags, pages.language.clone()));
    let t = pages.started;
    let made = DateTime::new(t.year().clamp(0, 9999) as u16).month(t.month() as u8).day(t.day() as u8).hour(t.hour() as u8).minute(t.minute() as u8).second(t.second() as u8);
    let offset = t.offset().local_minus_utc() / 60;
    let made = made.utc_offset_hour((offset / 60) as i8).utc_offset_minute((offset % 60).unsigned_abs() as u8);
    let mut about = Metadata::new().title(pages.title.clone()).creation_date(made);
    if let Some(l) = &pages.language {
        about = about.language(l.clone());
    }
    if pages.rtl {
        about = about.text_direction(TextDirection::RightToLeft);
    }
    document.set_metadata(about);
    document.finish().map_err(|e| anyhow!("PDF: {e}"))
}

fn pieces(pages: &Pages, setter: &mut Setter, width: f32) -> Vec<Piece> {
    let direction = |t: &str| reads_from_right(t).unwrap_or(pages.rtl);
    // A column for times, dots and boxes, on the side where reading begins.
    let beside = |rtl: bool, column: f32| if rtl { ((width - column, column), (0.0, width - column)) } else { ((0.0, column), (column, width - column)) };
    let longest = pages.blocks.iter().filter_map(|b| if let Block::Speech(s) = b { s.at.as_ref().map(String::len) } else { None }).max();
    let times = longest.map_or(0.0, |l| if l > 5 { 45.0 } else { 36.0 });
    let mut out: Vec<Piece> = Vec::new();
    for b in &pages.blocks {
        let first = !matches!(out.last(), Some(Piece { kind: Kind::Item | Kind::Text, .. }));
        match b {
            Block::Title(t) | Block::Heading(t) | Block::Text(t) | Block::Quiet(t) => {
                if t.is_empty() {
                    continue;
                }
                let (kind, look, before) = match b {
                    Block::Title(_) => (Kind::Title, TITLE, 0.0),
                    Block::Heading(_) => (Kind::Heading, HEADING, 22.0),
                    Block::Quiet(_) => (Kind::Text, QUIET, 5.0),
                    // The first paragraph keeps its distance from the date.
                    _ if out.len() == 2 => (Kind::Text, TEXT, 18.0),
                    _ => (Kind::Text, TEXT, if first { 6.0 } else { 8.0 }),
                };
                // The date goes along with the title.
                let rtl = if matches!(b, Block::Quiet(_)) { direction(&pages.title) } else { direction(t) };
                let set = setter.set(t.clone(), look, &[], (0.0, width), rtl, Alignment::Start);
                out.push(Piece { kind, before, mark: Mark::None, set });
            }
            Block::Items(items) => {
                for (i, t) in items.iter().filter(|t| !t.is_empty()).enumerate() {
                    let rtl = direction(t);
                    let (dot, text) = beside(rtl, 14.0);
                    let mark = Mark::Text(Box::new(setter.set("•".into(), Look(TEXT.0, TEXT.1, QUIET.2, false), &[], dot, rtl, Alignment::Start)));
                    let set = setter.set(t.clone(), TEXT, &[], text, rtl, Alignment::Start);
                    out.push(Piece { kind: Kind::Item, before: if i == 0 { 6.0 } else { 4.0 }, mark, set });
                }
            }
            Block::Tasks(tasks) => {
                for (i, t) in tasks.iter().filter(|t| !t.text.is_empty()).enumerate() {
                    let rtl = direction(&t.text);
                    let (_, text) = beside(rtl, 18.0);
                    let who = if t.who.is_empty() { String::new() } else { format!("\u{2003}{}", t.who.replace(' ', "\u{A0}").replace("\u{A0}·\u{A0}", "\u{A0}· ")) };
                    let looks = [(t.text.len()..t.text.len() + who.len(), QUIET)];
                    let set = setter.set(format!("{}{who}", t.text), TEXT, &looks[..usize::from(!who.is_empty())], text, rtl, Alignment::Start);
                    out.push(Piece { kind: Kind::Item, before: if i == 0 { 6.0 } else { 4.0 }, mark: Mark::Tick(t.done, if rtl { width - BOX } else { 0.0 }), set });
                }
            }
            Block::Speech(s) => {
                let rtl = direction(&s.text);
                let (at, text) = beside(rtl, times);
                let who = s.who.as_ref().map(|w| format!("{w}: ")).unwrap_or_default();
                let looks = [(0..who.len(), Look(TEXT.0, TEXT.1, 0x11, true))];
                let mark = s.at.as_ref().map_or(Mark::None, |a| Mark::Text(Box::new(setter.set(a.clone(), SMALL, &[], at, rtl, Alignment::Start))));
                let set = setter.set(format!("{who}{}", s.text), TEXT, &looks[..usize::from(!who.is_empty())], text, rtl, Alignment::Start);
                out.push(Piece { kind: Kind::Text, before: if first { 6.0 } else { 8.0 }, mark, set });
            }
        }
    }
    out
}

/// Which lines go on which page. No heading stands alone at the end of one, and no paragraph leaves
/// a single line behind.
fn arrange(pieces: &[Piece], room: f32) -> Vec<Vec<Shown>> {
    let top = |p: &Piece, line: usize| p.set.layout.get(line).map_or(0.0, |l| l.metrics().block_min_coord);
    let bottom = |p: &Piece, line: usize| p.set.layout.get(line).map_or(0.0, |l| l.metrics().block_max_coord);
    // Up to and including its second line.
    let begin = |p: &Piece| bottom(p, p.set.layout.len().clamp(1, 2) - 1);
    let mut sheets = vec![vec![]];
    let mut y = 0.0;
    for (i, p) in pieces.iter().enumerate() {
        let count = p.set.layout.len();
        if !sheets[sheets.len() - 1].is_empty() {
            y += p.before;
            let need = match pieces.get(i + 1) {
                Some(next) if p.kind == Kind::Heading => bottom(p, count.saturating_sub(1)) + next.before + begin(next),
                _ => begin(p),
            };
            if y + need > room {
                sheets.push(vec![]);
                y = 0.0;
            }
        }
        let mut from = 0;
        while from < count {
            let start = top(p, from);
            let fits = (from..count).take_while(|l| y + bottom(p, *l) - start <= room).count();
            let empty = sheets[sheets.len() - 1].is_empty();
            let left = count - from - fits;
            // Two lines go over together, if two stay.
            let take = if left == 1 && fits > 2 { fits - 1 } else { fits };
            if !empty && (take == 0 || (left > 0 && from == 0 && take == 1)) {
                sheets.push(vec![]);
                y = 0.0;
                continue;
            }
            let take = take.max(1);
            sheets.last_mut().expect("there is always one").push(Shown { piece: i, lines: from..from + take, y: y - start });
            y += bottom(p, from + take - 1) - start;
            from += take;
            if from < count {
                sheets.push(vec![]);
                y = 0.0;
            }
        }
    }
    sheets
}

/// What is a heading, a list, a paragraph: for those who have it read to them.
fn tree(pieces: &[Piece], tags: Vec<(Option<Identifier>, Vec<Identifier>)>, language: Option<String>) -> TagTree {
    let mut tree = TagTree::new().with_lang(language);
    let mut list: Option<TagGroup> = None;
    for (p, (mark, text)) in pieces.iter().zip(tags) {
        if p.kind != Kind::Item {
            list.take().into_iter().for_each(|l| tree.push(l));
        }
        let heading = |level: u16| Tag::Hn(NonZeroU16::new(level).unwrap_or(NonZeroU16::MIN), Some(p.set.text.clone()));
        let mut group = match p.kind {
            Kind::Title => TagGroup::new(heading(1)),
            Kind::Heading => TagGroup::new(heading(2)),
            Kind::Text => TagGroup::new(Tag::P),
            Kind::Item => TagGroup::new(Tag::LBody),
        };
        if p.kind == Kind::Item {
            text.into_iter().for_each(|t| group.push(t));
            let mut item = TagGroup::new(Tag::LI);
            if let Some(m) = mark {
                let mut label = TagGroup::new(Tag::Lbl);
                label.push(m);
                item.push(label);
            }
            item.push(group);
            list.get_or_insert_with(|| TagGroup::new(Tag::L(ListNumbering::Disc))).push(item);
        } else {
            mark.into_iter().chain(text).for_each(|t| group.push(t));
            tree.push(group);
        }
    }
    list.into_iter().for_each(|l| tree.push(l));
    tree
}

fn ink(grey: u8) -> Fill {
    Fill { paint: luma::Color::new(grey).into(), opacity: NormalizedF32::ONE, rule: Default::default() }
}

fn pen(grey: u8, width: f32) -> Stroke {
    Stroke { paint: luma::Color::new(grey).into(), width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }
}

const BOX: f32 = 8.6;

fn draw_box(surface: &mut Surface, done: bool, x: f32, base: f32) {
    let y = base - TEXT.0 * 0.36 - BOX / 2.0;
    surface.set_fill(None);
    surface.set_stroke(Some(pen(if done { 0x55 } else { 0x99 }, 0.8)));
    let (s, r) = (BOX, 1.9);
    // How far the handles of a curve are from its ends, for a quarter of a circle.
    let k = r * 0.448;
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + s - r, y);
    b.cubic_to(x + s - k, y, x + s, y + k, x + s, y + r);
    b.line_to(x + s, y + s - r);
    b.cubic_to(x + s, y + s - k, x + s - k, y + s, x + s - r, y + s);
    b.line_to(x + r, y + s);
    b.cubic_to(x + k, y + s, x, y + s - k, x, y + s - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + k, x + k, y, x + r, y);
    b.close();
    let draw = |surface: &mut Surface, path: Option<Path>| path.iter().for_each(|p| surface.draw_path(p));
    draw(surface, b.finish());
    if done {
        surface.set_stroke(Some(pen(0x22, 1.15)));
        let mut b = PathBuilder::new();
        b.move_to(x + 2.2, y + 4.5);
        b.line_to(x + 3.8, y + 6.1);
        b.line_to(x + 6.5, y + 2.7);
        draw(surface, b.finish());
    }
    surface.set_stroke(None);
}

/// A font, and how heavy or wide it was made.
type FontKey = (u64, u32, Vec<([u8; 4], u32)>);

#[derive(Default)]
struct Fonts(HashMap<FontKey, Option<Font>>);

impl Fonts {
    fn draw(&mut self, surface: &mut Surface, set: &Set, lines: Range<usize>, y: f32) {
        for line in set.layout.lines().skip(lines.start).take(lines.len()) {
            let m = line.metrics();
            let mut x = SIDE + set.x + m.offset + m.inline_min_coord;
            for run in line.runs() {
                let (data, synthesis) = (run.font(), run.synthesis());
                let settings = synthesis.variation_settings();
                let key = (data.data.id(), data.index, settings.clone().map(|(t, v)| (t.to_bytes(), v.to_bits())).collect());
                let font = self.0.entry(key).or_insert_with(|| {
                    let settings: Vec<_> = settings.map(|(t, v)| (krilla::text::Tag::new(&t.to_bytes()), v)).collect();
                    Font::new_variable(data.data.clone().into_raw_parts().0.into(), data.index, &settings)
                });
                let size = run.font_size();
                let mut glyphs: Vec<KrillaGlyph> = Vec::new();
                let mut style = None;
                let mut from = x;
                let mut show = |glyphs: &mut Vec<KrillaGlyph>, style: Option<u16>, x: f32| {
                    if let (Some(font), Some(style), false) = (font.as_ref(), style, glyphs.is_empty()) {
                        let grey = set.layout.styles()[usize::from(style)].brush;
                        surface.set_fill(Some(ink(grey)));
                        // The font has no bold one.
                        surface.set_stroke(synthesis.embolden().then(|| pen(grey, size * 0.028)));
                        surface.draw_glyphs(Point::from_xy(x, y + m.baseline), glyphs, font.clone(), &set.text, size, false);
                        surface.set_stroke(None);
                    }
                    glyphs.clear();
                };
                // From the right, the rest of a ligature comes before its beginning.
                let mut rest: Option<usize> = None;
                for cluster in run.visual_clusters() {
                    let mut range = cluster.text_range();
                    if cluster.is_ligature_continuation() {
                        if run.is_rtl() {
                            rest = Some(rest.unwrap_or(range.end).max(range.end));
                        } else if let Some(last) = glyphs.last_mut() {
                            last.text_range.end = range.end;
                        }
                        continue;
                    }
                    range.end = rest.take().unwrap_or(range.end);
                    if cluster.is_hard_line_break() {
                        continue;
                    }
                    if style != Some(cluster.style_index()) {
                        show(&mut glyphs, style, from);
                        (style, from) = (Some(cluster.style_index()), x);
                    }
                    for g in cluster.glyphs() {
                        glyphs.push(KrillaGlyph::new(GlyphId::new(g.id), g.advance / size, g.x / size, g.y / size, 0.0, range.clone(), None));
                        x += g.advance;
                    }
                }
                show(&mut glyphs, style, from);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Mac has a font for all of these. What the others have depends.
    #[cfg(target_os = "macos")]
    #[test]
    fn export_finds_letters() {
        let texts = [
            "→ ← ↔ ⇒ ✓ ✗ ★ ☆ ☐ ☑ ● ■ – — … „“ «» € ₺ ₽ ₹ £ № ° ± × ÷ ≈ ≠ ≤ ≥ ∞ √ π µ ½ ² ™ © 𝕏", "Türkçe ığüşöç Tiếng Việt Ελληνικά Русский Українська ґєії",
            "العربية ٠١٢ فارسی پچژگ اردو ٹڈے", "עברית שָׁלוֹם", "हिन्दी क्षत्रिय", "ภาษาไทย น้ำ", "简体中文 繁體中文 龘", "日本語 カタカナ ﾊﾝｶｸ", "한국어", "🎉👩‍💻🇹🇷👍🏽", "বাংলা தமிழ் తెలుగు ქართული Հայերեն አማርኛ ខ្មែរ မြန်မာ ລາວ",
        ];
        for bold in [false, true] {
            for text in texts {
                let pages = Pages { title: String::new(), blocks: vec![Block::Text(text.into())], language: None, rtl: false, letter: false, started: chrono::Local::now() };
                let set = Setter::new(&pages).set(text.into(), Look(10.5, 15.0, 0, bold), &[], (0.0, 400.0), false, Alignment::Start);
                let missing: Vec<&str> = set
                    .layout
                    .lines()
                    .flat_map(|l| l.runs().collect::<Vec<_>>())
                    .flat_map(|r| r.clusters().filter(|c| c.glyphs().any(|g| g.id == 0)).map(|c| &text[c.text_range()]).collect::<Vec<_>>())
                    .collect();
                assert!(missing.is_empty(), "{missing:?} of {text}");
            }
        }
    }

    #[test]
    fn export_fills_pages() {
        let text = |lines: usize| vec!["One line"; lines].join("\n");
        for shift in 1..60 {
            let mut blocks = vec![Block::Title("Plan".into())];
            for i in 0..40 {
                blocks.push(Block::Heading(format!("Part {i}")));
                blocks.push(Block::Text(text(1 + (i * 7 + shift) % 9)));
            }
            // Longer than two pages.
            blocks.push(Block::Text(text(130 + shift)));
            let pages = Pages { title: "Plan".into(), blocks, language: None, rtl: false, letter: false, started: chrono::Local::now() };
            let pieces = pieces(&pages, &mut Setter::new(&pages), 400.0);
            let sheets = arrange(&pieces, 700.0);
            let mut next = (0, 0);
            for sheet in &sheets {
                let last = sheet.last().unwrap();
                assert!(pieces[last.piece].kind != Kind::Heading, "a heading alone at the end");
                for s in sheet {
                    let count = pieces[s.piece].set.layout.len();
                    assert_eq!((s.piece, s.lines.start), next);
                    assert!(s.lines.len() > 1 || count == 1, "a line alone: {:?} of {count}", s.lines);
                    let bottom = pieces[s.piece].set.layout.get(s.lines.end - 1).unwrap().metrics().block_max_coord;
                    assert!(s.y + bottom <= 700.1);
                    next = if s.lines.end == count { (s.piece + 1, 0) } else { (s.piece, s.lines.end) };
                }
            }
            assert_eq!(next, (pieces.len(), 0));
        }
    }

    #[test]
    fn export_says_when_there_is_no_font() {
        use parley::fontique::{Collection, CollectionOptions};
        let pages = Pages { title: "Plan".into(), blocks: vec![Block::Title("Plan".into())], language: None, rtl: false, letter: false, started: chrono::Local::now() };
        let mut setter = Setter::new(&pages);
        setter.fonts.collection = Collection::new(CollectionOptions { system_fonts: false, ..Default::default() });
        assert!(compose(&pages, &mut setter).unwrap_err().to_string().starts_with("There is no font"));
    }
}

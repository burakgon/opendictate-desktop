//! A meeting for Word, and for everything else that opens its files: real headings, lists and boxes
//! to tick, to go on writing.

use std::io::Write;

use anyhow::Result;
use flate2::{write::DeflateEncoder, Compression, Crc};

use super::{from_right, reads_from_right, Block, Pages};

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const MAIN: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub fn write(pages: &Pages) -> Result<Vec<u8>> {
    let kind = |of: &str| format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{of}+xml");
    let part = |name: &str, of: &str| format!(r#"<Override PartName="/{name}" ContentType="{of}"/>"#);
    let types = [
        part("word/document.xml", &kind("document.main")),
        part("word/styles.xml", &kind("styles")),
        part("word/numbering.xml", &kind("numbering")),
        part("word/settings.xml", &kind("settings")),
        part("word/footer1.xml", &kind("footer")),
        part("docProps/core.xml", "application/vnd.openxmlformats-package.core-properties+xml"),
    ];
    let types = format!(
        r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{}</Types>"#,
        types.concat()
    );
    let relations = |list: &[(&str, &str)]| {
        let one = |(i, (of, to)): (usize, &(&str, &str))| format!(r#"<Relationship Id="rId{}" Type="{of}" Target="{to}"/>"#, i + 1);
        format!(r#"{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#, list.iter().enumerate().map(one).collect::<String>())
    };
    let of = |what: &str| format!("{RELATIONS}/{what}");
    let outer = relations(&[(&of("officeDocument"), "word/document.xml"), ("http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties", "docProps/core.xml")]);
    let inner = relations(&[(&of("styles"), "styles.xml"), (&of("numbering"), "numbering.xml"), (&of("settings"), "settings.xml"), (&of("footer"), "footer1.xml")]);
    zip(&[
        ("[Content_Types].xml", types),
        ("_rels/.rels", outer),
        ("docProps/core.xml", about(pages)),
        ("word/_rels/document.xml.rels", inner),
        ("word/document.xml", document(pages)),
        ("word/styles.xml", styles(pages)),
        ("word/numbering.xml", numbering()),
        ("word/settings.xml", settings()),
        ("word/footer1.xml", footer()),
    ])
}

/// `text` has no characters that XML can't have: [`super::clean`] has seen to that.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn about(pages: &Pages) -> String {
    let language = pages.language.as_ref().map(|l| format!("<dc:language>{}</dc:language>", escape(l))).unwrap_or_default();
    let made = pages.started.to_utc().format("%Y-%m-%dT%H:%M:%SZ");
    format!(
        r#"{HEAD}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{}</dc:title>{language}<dcterms:created xsi:type="dcterms:W3CDTF">{made}</dcterms:created></cp:coreProperties>"#,
        escape(&pages.title)
    )
}

/// A piece of text. `style` is what XML says about how it looks. `rtl`: it stands in a paragraph that
/// is read from the right, also when it is a name with a colon behind it, or a time.
fn run(text: &str, style: &str, rtl: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let rtl = if rtl || text.chars().any(from_right) { "<w:rtl/>" } else { "" };
    let style = if style.is_empty() && rtl.is_empty() { String::new() } else { format!("<w:rPr>{style}{rtl}</w:rPr>") };
    let lines: Vec<String> = text.split('\n').map(|l| format!(r#"<w:t xml:space="preserve">{}</w:t>"#, escape(l))).collect();
    format!("<w:r>{style}{}</w:r>", lines.join("<w:br/>"))
}

/// One that can be ticked.
fn tick_box(done: bool) -> String {
    let font = r#"<w:rFonts w:ascii="Segoe UI Symbol" w:hAnsi="Segoe UI Symbol" w:eastAsia="Segoe UI Symbol" w:cs="Segoe UI Symbol"/>"#;
    format!(
        r#"<w:sdt><w:sdtPr><w14:checkbox><w14:checked w14:val="{}"/><w14:checkedState w14:val="2611" w14:font="Segoe UI Symbol"/><w14:uncheckedState w14:val="2610" w14:font="Segoe UI Symbol"/></w14:checkbox></w:sdtPr><w:sdtContent><w:r><w:rPr>{font}</w:rPr><w:t>{}</w:t></w:r></w:sdtContent></w:sdt>"#,
        u8::from(done),
        if done { '☑' } else { '☐' }
    )
}

/// Room beside the text for something small, in twentieths of a point. It isn't left to the style,
/// because the preview of macOS doesn't look there.
fn hanging(room: u32) -> String {
    format!(r#"<w:tabs><w:tab w:val="left" w:pos="{room}"/></w:tabs>|<w:ind w:left="{room}" w:hanging="{room}"/>"#)
}

const TAB: &str = "<w:r><w:tab/></w:r>";
const QUIET: &str = r#"<w:rStyle w:val="Quiet"/>"#;

fn document(pages: &Pages) -> String {
    let direction = |t: &str| reads_from_right(t).unwrap_or(pages.rtl);
    let paragraph = |style: &str, more: &str, rtl: bool, content: &str| {
        let style = if style.is_empty() { String::new() } else { format!(r#"<w:pStyle w:val="{style}"/>"#) };
        // The order of these is fixed, and what stands beside the text comes before it.
        let (tabs, more) = more.split_once('|').unwrap_or(("", more));
        format!("<w:p><w:pPr>{style}{tabs}{}{more}</w:pPr>{content}</w:p>", if rtl { "<w:bidi/>" } else { "" })
    };
    let simple = |style: &str, text: &str| paragraph(style, "", direction(text), &run(text, "", direction(text)));
    let mut body = String::new();
    for b in &pages.blocks {
        match b {
            Block::Title(t) => body += &simple("Title", t),
            Block::Quiet(t) => body += &paragraph("Subtitle", "", pages.rtl, &run(t, "", pages.rtl)),
            Block::Heading(t) => body += &simple("Heading1", t),
            Block::Text(t) => body += &simple("", t),
            Block::Items(items) => items.iter().for_each(|t| body += &simple("ListBullet", t)),
            Block::Tasks(tasks) => {
                for t in tasks {
                    let rtl = direction(&t.text);
                    let who = if t.who.is_empty() { String::new() } else { run(&format!("  {}", t.who), QUIET, rtl) };
                    body += &paragraph("Task", &hanging(397), rtl, &(tick_box(t.done) + TAB + &run(&t.text, "", rtl) + &who));
                }
            }
            Block::Speech(s) => {
                let rtl = direction(&s.text);
                let at = s.at.as_ref().map(|a| run(a, QUIET, rtl) + TAB).unwrap_or_default();
                let who = s.who.as_ref().map(|w| run(&format!("{w}:"), "<w:b/><w:bCs/>", rtl) + &run(" ", "", rtl)).unwrap_or_default();
                // Without times there is nothing to stand beside the text.
                let more = if s.at.is_some() { hanging(794) } else { String::new() };
                body += &paragraph("Speech", &more, rtl, &(at + &who + &run(&s.text, "", rtl)));
            }
        }
    }
    let (w, h) = if pages.letter { (12240, 15840) } else { (11906, 16838) };
    let rtl = if pages.rtl { "<w:bidi/>" } else { "" };
    format!(
        r#"{HEAD}<w:document xmlns:w="{MAIN}" xmlns:r="{RELATIONS}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" mc:Ignorable="w14"><w:body>{body}<w:sectPr><w:footerReference w:type="default" r:id="rId4"/><w:pgSz w:w="{w}" w:h="{h}"/><w:pgMar w:top="1361" w:right="1474" w:bottom="1361" w:left="1474" w:header="709" w:footer="709" w:gutter="0"/><w:titlePg/>{rtl}</w:sectPr></w:body></w:document>"#
    )
}

fn styles(pages: &Pages) -> String {
    let language = pages.language.as_deref().unwrap_or("en");
    let main = language.split('-').next().unwrap_or_default();
    // Which Chinese or Japanese font it is decides what some characters look like.
    let east = match (main, language) {
        ("ja", _) => "Yu Gothic",
        ("ko", _) => "Malgun Gothic",
        (_, "zh-TW" | "zh-HK" | "zh-Hant") => "Microsoft JhengHei",
        _ => "Microsoft YaHei",
    };
    let tag = match main {
        "ja" | "ko" | "zh" => format!(r#"<w:lang w:eastAsia="{language}"/>"#),
        "ar" | "he" | "fa" | "ur" => format!(r#"<w:lang w:bidi="{language}"/>"#),
        _ => format!(r#"<w:lang w:val="{language}"/>"#),
    };
    let size = |n: u32| format!(r#"<w:sz w:val="{n}"/><w:szCs w:val="{n}"/>"#);
    let style = |id: &str, name: &str, more: &str, paragraph: &str, run: &str| {
        let ours = if ["Task", "Speech"].contains(&id) { r#" w:customStyle="1""# } else { "" };
        format!(r#"<w:style w:type="paragraph"{ours} w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/>{more}<w:qFormat/><w:pPr>{paragraph}</w:pPr><w:rPr>{run}</w:rPr></w:style>"#)
    };
    let next = r#"<w:next w:val="Normal"/>"#;
    let bold = "<w:b/><w:bCs/>";
    let list = [
        style("Title", "Title", next, r#"<w:keepNext/><w:spacing w:after="60" w:line="240" w:lineRule="auto"/>"#, &format!("{bold}{}", size(40))),
        style("Subtitle", "Subtitle", next, r#"<w:spacing w:after="320"/>"#, &format!(r#"<w:color w:val="737373"/>{}"#, size(19))),
        style("Heading1", "heading 1", next, r#"<w:keepNext/><w:keepLines/><w:spacing w:before="360" w:after="100"/><w:outlineLvl w:val="0"/>"#, &format!("{bold}{}", size(26))),
        style("ListBullet", "List Bullet", "", r#"<w:numPr><w:numId w:val="1"/></w:numPr><w:spacing w:after="60"/>"#, ""),
        style("Task", "Task", "", r#"<w:spacing w:after="60"/>"#, ""),
        style("Speech", "Speech", "", r#"<w:spacing w:after="140"/>"#, ""),
    ];
    format!(
        r#"{HEAD}<w:styles xmlns:w="{MAIN}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="{east}" w:cs="Arial"/>{}{tag}</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="140" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/><w:uiPriority w:val="1"/><w:semiHidden/></w:style><w:style w:type="character" w:customStyle="1" w:styleId="Quiet"><w:name w:val="Quiet"/><w:rPr><w:color w:val="737373"/>{}</w:rPr></w:style>{}</w:styles>"#,
        size(22),
        size(18),
        list.concat()
    )
}

fn numbering() -> String {
    format!(
        r#"{HEAD}<w:numbering xmlns:w="{MAIN}"><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:pStyle w:val="ListBullet"/><w:lvlText w:val="•"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="397" w:hanging="284"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    )
}

/// Without this, Word takes it for a file of 2007.
fn settings() -> String {
    format!(r#"{HEAD}<w:settings xmlns:w="{MAIN}"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#)
}

/// The number of the page. The first page has none, so a short document has none at all.
fn footer() -> String {
    format!(r#"{HEAD}<w:ftr xmlns:w="{MAIN}"><w:p><w:pPr><w:spacing w:after="0"/><w:jc w:val="center"/></w:pPr><w:fldSimple w:instr=" PAGE "><w:r><w:rPr><w:rStyle w:val="Quiet"/></w:rPr><w:t>2</w:t></w:r></w:fldSimple></w:p></w:ftr>"#)
}

fn zip(files: &[(&str, String)]) -> Result<Vec<u8>> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, content) in files {
        let mut crc = Crc::new();
        crc.update(content.as_bytes());
        let mut packed = DeflateEncoder::new(Vec::new(), Compression::default());
        packed.write_all(content.as_bytes())?;
        let packed = packed.finish()?;
        let mut about = Vec::new();
        // Version 2.0, names in UTF-8, deflated, on 1 January 1980.
        [20u16, 1 << 11, 8, 0, 0x21].iter().for_each(|v| about.extend(v.to_le_bytes()));
        [crc.sum(), u32::try_from(packed.len())?, u32::try_from(content.len())?].iter().for_each(|v| about.extend(v.to_le_bytes()));
        [name.len() as u16, 0].iter().for_each(|v| about.extend(v.to_le_bytes()));
        let at = u32::try_from(out.len())?;
        out.extend(b"PK\x03\x04");
        out.extend(&about);
        out.extend(name.as_bytes());
        out.extend(packed);
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&about);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (at, count) = (u32::try_from(out.len())?, files.len() as u16);
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    [count, count].iter().for_each(|v| out.extend(v.to_le_bytes()));
    [list.len() as u32, at].iter().for_each(|v| out.extend(v.to_le_bytes()));
    out.extend([0; 2]);
    Ok(out)
}

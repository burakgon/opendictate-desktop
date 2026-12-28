//! A meeting as a document: Markdown for files and note apps, HTML for pasting into e-mails, and the
//! files that people send, print, go on writing in, or show below a video.

mod pdf;
mod sound;
mod subtitles;
mod word;

use anyhow::{bail, Result};
use chrono::{DateTime, Local};

use super::{
    summary::{clock, Summary},
    transcribe::Transcript,
};

pub use sound::{sound, sounds};

/// What a file is, by the end of its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum End {
    Pdf,
    Docx,
    Txt,
    Srt,
    Vtt,
    Md,
    Wav,
    Mp3,
    Flac,
    M4a,
}

impl End {
    pub fn ext(self) -> &'static str {
        match self {
            End::Pdf => "pdf",
            End::Docx => "docx",
            End::Txt => "txt",
            End::Srt => "srt",
            End::Vtt => "vtt",
            End::Md => "md",
            End::Wav => "wav",
            End::Mp3 => "mp3",
            End::Flac => "flac",
            End::M4a => "m4a",
        }
    }
}

/// What of a meeting goes into a file.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub struct Parts {
    pub summary: bool,
    pub transcript: bool,
    pub notes: bool,
    /// Who said it, in the transcript.
    pub names: bool,
    /// When it was said.
    pub times: bool,
}

impl Parts {
    const ALL: Parts = Parts { summary: true, transcript: true, notes: true, names: true, times: true };
}

/// Section titles in the language of the record, so that a shared document speaks one language.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Headings {
    pub decisions: &'static str,
    pub actions: &'static str,
    pub questions: &'static str,
    pub notes: &'static str,
    pub transcript: &'static str,
}

pub fn headings(language: &str) -> Headings {
    let h = |decisions, actions, questions, notes, transcript| Headings { decisions, actions, questions, notes, transcript };
    match language.split(['-', '_']).next().unwrap_or_default().to_lowercase().as_str() {
        "tr" => h("Kararlar", "Yapılacaklar", "Açık sorular", "Notlar", "Döküm"),
        "de" => h("Entscheidungen", "Aufgaben", "Offene Fragen", "Notizen", "Mitschrift"),
        "fr" => h("Décisions", "À faire", "Questions ouvertes", "Notes", "Transcription"),
        "es" => h("Decisiones", "Tareas", "Preguntas abiertas", "Notas", "Transcripción"),
        "it" => h("Decisioni", "Attività", "Domande aperte", "Note", "Trascrizione"),
        "pt" => h("Decisões", "Tarefas", "Questões em aberto", "Notas", "Transcrição"),
        "nl" => h("Besluiten", "Acties", "Open vragen", "Notities", "Transcript"),
        "pl" => h("Decyzje", "Zadania", "Otwarte pytania", "Notatki", "Transkrypcja"),
        "ru" => h("Решения", "Задачи", "Открытые вопросы", "Заметки", "Расшифровка"),
        "uk" => h("Рішення", "Завдання", "Відкриті питання", "Нотатки", "Розшифровка"),
        "cs" => h("Rozhodnutí", "Úkoly", "Otevřené otázky", "Poznámky", "Přepis"),
        "sv" => h("Beslut", "Att göra", "Öppna frågor", "Anteckningar", "Transkription"),
        "da" => h("Beslutninger", "Opgaver", "Åbne spørgsmål", "Noter", "Transskription"),
        "no" | "nb" | "nn" => h("Beslutninger", "Oppgaver", "Åpne spørsmål", "Notater", "Transkripsjon"),
        "fi" => h("Päätökset", "Tehtävät", "Avoimet kysymykset", "Muistiinpanot", "Litterointi"),
        "hu" => h("Döntések", "Teendők", "Nyitott kérdések", "Jegyzetek", "Átirat"),
        "ro" => h("Decizii", "Sarcini", "Întrebări deschise", "Note", "Transcriere"),
        "el" => h("Αποφάσεις", "Ενέργειες", "Ανοιχτά ερωτήματα", "Σημειώσεις", "Απομαγνητοφώνηση"),
        "ar" => h("القرارات", "المهام", "أسئلة مفتوحة", "ملاحظات", "النص"),
        "he" => h("החלטות", "משימות", "שאלות פתוחות", "הערות", "תמליל"),
        "id" => h("Keputusan", "Tindak lanjut", "Pertanyaan terbuka", "Catatan", "Transkrip"),
        "vi" => h("Quyết định", "Việc cần làm", "Câu hỏi còn mở", "Ghi chú", "Bản ghi"),
        "ja" => h("決定事項", "アクション", "未解決の点", "メモ", "文字起こし"),
        "ko" => h("결정 사항", "할 일", "미해결 질문", "메모", "녹취록"),
        "zh" => h("决定", "待办事项", "未决问题", "笔记", "文字记录"),
        _ => h("Decisions", "To do", "Open questions", "Notes", "Transcript"),
    }
}

/// What goes into the document.
pub struct Document<'a> {
    pub title: &'a str,
    /// Unix milliseconds.
    pub started: u64,
    pub secs: f32,
    pub summary: Option<&'a Summary>,
    pub notes: &'a str,
    pub transcript: Option<&'a Transcript>,
    pub people: Vec<String>,
    /// What the user is called. Whoever gets a file doesn't know who "Me" is.
    pub me: &'a str,
    /// The lines of the transcript in another language.
    pub translated: Option<&'a [String]>,
}

struct Task {
    done: bool,
    text: String,
    /// Who does it, and by when.
    who: String,
}

/// What somebody said until somebody else spoke.
struct Speech {
    /// `None` when nobody can tell, or names are left out.
    who: Option<String>,
    at: Option<String>,
    text: String,
}

enum Block {
    Title(String),
    Heading(String),
    Text(String),
    Quiet(String),
    Items(Vec<String>),
    Tasks(Vec<Task>),
    Speech(Speech),
}

/// A document that only has to be put on paper.
struct Pages {
    title: String,
    blocks: Vec<Block>,
    /// Its language as the web has it, where it is known.
    language: Option<String>,
    /// Most of it is written from right to left.
    rtl: bool,
    /// US Letter instead of A4.
    letter: bool,
    started: DateTime<Local>,
}

impl Document<'_> {
    /// Everything but sound.
    pub fn file(&self, end: End, parts: Parts) -> Result<Vec<u8>> {
        Ok(match end {
            End::Pdf => pdf::write(&self.pages(parts))?,
            End::Docx => word::write(&self.pages(parts))?,
            End::Txt => self.plain(parts).into_bytes(),
            End::Md => self.marked(parts).into_bytes(),
            End::Srt => subtitles::srt(&self.cues(parts.names)).into_bytes(),
            End::Vtt => subtitles::vtt(&self.cues(parts.names)).into_bytes(),
            End::Wav | End::Mp3 | End::Flac | End::M4a => bail!("A {} file has the sound of a meeting in it, not its text.", end.ext()),
        })
    }

    fn when(&self) -> DateTime<Local> {
        DateTime::from_timestamp_millis(self.started as i64).unwrap_or_default().into()
    }

    /// What it is written in, as far as anybody knows.
    fn language(&self) -> Option<&str> {
        let spoken = if self.translated.is_some() { None } else { self.transcript.and_then(|t| t.language.as_deref()) };
        // Some models say "english" instead of "en".
        let tag = |l: &&str| l.split(['-', '_']).next().is_some_and(|p| (2..=3).contains(&p.len())) && l.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
        self.summary.map(|s| s.language.as_str()).filter(tag).or(spoken.filter(tag))
    }

    /// The user by their name.
    fn named(&self, label: &str) -> String {
        if label == "Me" && !self.me.trim().is_empty() { self.me.trim().into() } else { label.into() }
    }

    fn line(&self, i: usize, own: &str) -> String {
        clean(self.translated.and_then(|t| t.get(i)).map_or(own, String::as_str)).replace('\n', " ").trim().into()
    }

    /// Date, length and people, the way they are written in the language of the document.
    fn about(&self, parts: Parts) -> String {
        let (when, language) = (self.when(), self.language().unwrap_or("en"));
        let date = when.format(match language.split(['-', '_']).next().unwrap_or_default() {
            "en" => "%-d %B %Y",
            "de" | "tr" | "ru" | "uk" | "pl" | "cs" | "fi" | "no" | "nb" | "nn" | "ro" | "da" => "%d.%m.%Y",
            "fr" | "es" | "it" | "pt" | "el" | "vi" | "id" | "he" | "ar" => "%d/%m/%Y",
            "nl" => "%d-%m-%Y",
            "ja" | "zh" => "%Y年%-m月%-d日",
            "ko" => "%Y년 %-m월 %-d일",
            _ => "%Y-%m-%d",
        });
        let time = when.format(if language.starts_with("en") && twelve() { "%-I:%M %p" } else { "%H:%M" });
        let minutes = (self.secs / 60.0).round() as u32;
        let length = match (minutes / 60, minutes % 60) {
            _ if self.secs < 59.5 => format!("{} s", self.secs.max(0.0).round()),
            (0, m) => format!("{m} min"),
            (h, 0) => format!("{h} h"),
            (h, m) => format!("{h} h {m} min"),
        };
        let mut about = vec![format!("{date}, {time}"), length];
        // Who leaves out the names doesn't want them up here either.
        if !self.people.is_empty() && (parts.names || !parts.transcript) {
            about.push(self.people.iter().map(|p| self.named(p)).collect::<Vec<_>>().join(", "));
        }
        // Between words that go from right to left, numbers would change places with each other.
        if ["ar", "he", "fa", "ur"].contains(&language.split(['-', '_']).next().unwrap_or_default()) {
            about[..2].iter_mut().for_each(|a| *a = format!("\u{2066}{a}\u{2069}"));
        }
        about.join(" · ")
    }

    /// The same for notes apps, which sort by it.
    fn about_briefly(&self) -> String {
        let mut about = vec![self.when().format("%Y-%m-%d %H:%M").to_string(), format!("{} min", ((self.secs / 60.0).round() as u32).max(1))];
        if !self.people.is_empty() {
            about.push(self.people.iter().map(|p| self.named(p)).collect::<Vec<_>>().join(", "));
        }
        about.join(" · ")
    }

    fn blocks(&self, parts: Parts, about: String) -> Vec<Block> {
        let line = |t: &str| clean(t).split_whitespace().collect::<Vec<_>>().join(" ");
        let mut out = vec![Block::Title(line(self.title)), Block::Quiet(line(&about))];
        let h = headings(self.language().unwrap_or("en"));
        let texts = |points: &[super::summary::Point]| Block::Items(points.iter().map(|p| line(&p.text)).collect());
        let paragraphs = |text: &str| -> Vec<Block> { clean(text).split("\n\n").map(str::trim).filter(|p| !p.is_empty()).map(|p| Block::Text(p.into())).collect() };
        if let Some(s) = self.summary.filter(|_| parts.summary) {
            out.extend(paragraphs(&s.overview));
            if !s.decisions.is_empty() {
                out.extend([Block::Heading(h.decisions.into()), texts(&s.decisions)]);
            }
            if !s.actions.is_empty() {
                let task = |a: &super::summary::Action| {
                    let owner = a.owner.as_deref().map(|o| self.named(o));
                    let who: Vec<String> = [owner, a.due.clone()].into_iter().flatten().filter(|v| !v.trim().is_empty()).collect();
                    Task { done: a.done, text: line(&a.task), who: line(&who.join(" · ")) }
                };
                out.extend([Block::Heading(h.actions.into()), Block::Tasks(s.actions.iter().map(task).collect())]);
            }
            for t in &s.topics {
                out.extend([Block::Heading(line(&t.title)), texts(&t.points)]);
            }
            if !s.questions.is_empty() {
                out.extend([Block::Heading(h.questions.into()), texts(&s.questions)]);
            }
        }
        if parts.notes && !self.notes.trim().is_empty() {
            out.push(Block::Heading(h.notes.into()));
            out.extend(paragraphs(self.notes));
        }
        if let Some(t) = self.transcript.filter(|t| parts.transcript && !t.lines.is_empty()) {
            out.push(Block::Heading(h.transcript.into()));
            let labels = t.labels();
            let mut last: Option<Option<u32>> = None;
            for (i, l) in t.lines.iter().enumerate() {
                let text = self.line(i, &l.text);
                if text.is_empty() {
                    continue;
                }
                let person = l.speaker.and_then(|s| t.person(s)).map(|p| p.id);
                match out.last_mut() {
                    Some(Block::Speech(s)) if last == Some(person) => {
                        // Chinese and Japanese sentences follow each other without a space.
                        if !(s.text.ends_with(spaceless) && text.starts_with(spaceless)) {
                            s.text.push(' ');
                        }
                        s.text.push_str(&text);
                    }
                    _ => {
                        let who = person.filter(|_| parts.names).and_then(|p| labels.get(&p)).map(|l| line(&self.named(l)));
                        out.push(Block::Speech(Speech { who, at: parts.times.then(|| clock(l.start)), text }));
                    }
                }
                last = Some(person);
            }
        }
        out
    }

    fn pages(&self, parts: Parts) -> Pages {
        let blocks = self.blocks(parts, self.about(parts));
        let (mut right, mut left) = (0, 0);
        let mut count = |t: &str| t.chars().filter(|c| c.is_alphabetic()).for_each(|c| *if from_right(c) { &mut right } else { &mut left } += 1);
        for b in &blocks {
            match b {
                Block::Title(t) | Block::Heading(t) | Block::Text(t) => count(t),
                Block::Items(items) => items.iter().for_each(|t| count(t)),
                Block::Tasks(tasks) => tasks.iter().for_each(|t| count(&t.text)),
                Block::Speech(s) => count(&s.text),
                Block::Quiet(_) => {}
            }
        }
        let title = if let Some(Block::Title(t)) = blocks.first() { t.clone() } else { String::new() };
        let language = self.language().map(|l| l.replace('_', "-"));
        Pages { title, blocks, language, rtl: right > left, letter: crate::platform::letter_paper(), started: self.when() }
    }

    fn cues(&self, names: bool) -> Vec<subtitles::Cue> {
        let Some(t) = self.transcript else { return vec![] };
        let labels = t.labels();
        let name = |s: u32| labels.get(&t.person(s)?.id).map(|l| clean(&self.named(l)).split_whitespace().collect::<Vec<_>>().join(" "));
        let lines = t.lines.iter().enumerate().map(|(i, l)| subtitles::Said {
            start: l.start,
            end: l.end,
            who: l.speaker.filter(|_| names).and_then(name),
            text: self.line(i, &l.text),
        });
        subtitles::cues(lines.collect())
    }

    /// Text without any marks. Whatever opens it wraps the lines.
    fn plain(&self, parts: Parts) -> String {
        let blocks = self.blocks(parts, self.about(parts));
        let turkish = self.language().is_some_and(|l| ["tr", "az"].contains(&l.split(['-', '_']).next().unwrap_or_default()));
        let upper = |t: &str| if turkish { t.replace('i', "İ").to_uppercase() } else { t.to_uppercase() };
        let mut out = String::new();
        for b in &blocks {
            out += &match b {
                Block::Title(t) => format!("{t}\n"),
                Block::Heading(t) => format!("\n{}\n\n", upper(t)),
                Block::Text(t) | Block::Quiet(t) => format!("{t}\n\n"),
                Block::Items(items) => items.iter().map(|i| format!("- {i}\n")).collect::<String>() + "\n",
                Block::Tasks(tasks) => {
                    let line = |t: &Task| format!("[{}] {}{}{}\n", if t.done { "x" } else { " " }, t.text, if t.who.is_empty() { "" } else { " · " }, t.who);
                    tasks.iter().map(line).collect::<String>() + "\n"
                }
                Block::Speech(s) => {
                    let who = s.who.as_ref().map(|w| format!("{w}: ")).unwrap_or_default();
                    let at = s.at.as_ref().map(|a| format!("{a}  ")).unwrap_or_default();
                    format!("{at}{who}{}\n\n", s.text)
                }
            };
        }
        out.trim_end().to_string() + "\n"
    }

    pub fn markdown(&self) -> String {
        self.marked(Parts::ALL)
    }

    fn marked(&self, parts: Parts) -> String {
        let about = if parts.names || !parts.transcript { self.about_briefly() } else { Document { people: vec![], ..*self }.about_briefly() };
        let mut out = String::new();
        for b in self.blocks(parts, about) {
            out += &match b {
                Block::Title(t) => format!("# {t}\n\n"),
                Block::Heading(t) => format!("## {t}\n\n"),
                Block::Text(t) => format!("{t}\n\n"),
                Block::Quiet(t) => format!("*{t}*\n\n"),
                Block::Items(items) => items.iter().map(|i| format!("- {i}\n")).collect::<String>() + "\n",
                Block::Tasks(tasks) => {
                    let line = |t: &Task| {
                        let who = if t.who.is_empty() { String::new() } else { format!(" · {}", t.who) };
                        format!("- [{}] {}{who}\n", if t.done { "x" } else { " " }, t.text)
                    };
                    tasks.iter().map(line).collect::<String>() + "\n"
                }
                Block::Speech(s) => {
                    let who = parts.names.then(|| format!("**{}**", s.who.as_deref().unwrap_or("?")));
                    let head: Vec<String> = [who, s.at].into_iter().flatten().collect();
                    format!("{}{}{}\n\n", head.join(" "), if head.is_empty() { "" } else { "  \n" }, s.text)
                }
            };
        }
        out.trim_end().to_string() + "\n"
    }

    pub fn html(&self) -> String {
        let e = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\n', "<br>");
        let mut out = String::from("<meta charset=\"utf-8\">");
        for b in self.blocks(Parts::ALL, self.about_briefly()) {
            out += &match b {
                Block::Title(t) => format!("<h2>{}</h2>", e(&t)),
                Block::Heading(t) => format!("<h3>{}</h3>", e(&t)),
                Block::Text(t) => format!("<p>{}</p>", e(&t)),
                Block::Quiet(t) => format!("<p><em>{}</em></p>", e(&t)),
                Block::Items(items) => format!("<ul>{}</ul>", items.iter().map(|i| format!("<li>{}</li>", e(i))).collect::<String>()),
                Block::Tasks(tasks) => {
                    let item = |t: &Task| {
                        let task = if t.done { format!("<s>{}</s>", e(&t.text)) } else { e(&t.text) };
                        let who = if t.who.is_empty() { String::new() } else { format!(" · <strong>{}</strong>", e(&t.who)) };
                        format!("<li>{task}{who}</li>")
                    };
                    format!("<ul>{}</ul>", tasks.iter().map(item).collect::<String>())
                }
                Block::Speech(s) => format!("<p><strong>{}</strong> {}<br>{}</p>", e(s.who.as_deref().unwrap_or("?")), s.at.unwrap_or_default(), e(&s.text)),
            };
        }
        out
    }
}

/// Without characters that aren't text. No XML may have them, and no font draws them.
fn clean(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\n' | '\u{2028}' | '\u{2029}' => Some('\n'),
            '\t' => Some(' '),
            '\u{FFFC}' | '\u{FFFE}' | '\u{FFFF}' | '\u{FEFF}' => None,
            c => (!c.is_control()).then_some(c),
        })
        .collect()
}

/// Letters of Hebrew, Arabic and others that go from right to left.
fn from_right(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}' | '\u{10800}'..='\u{10FFF}' | '\u{1E800}'..='\u{1EFFF}')
}

/// Whether a paragraph is read from the right, by its first letter.
fn reads_from_right(text: &str) -> Option<bool> {
    text.chars().find(|c| c.is_alphabetic()).map(from_right)
}

/// Writing that has no spaces between its sentences.
fn spaceless(c: char) -> bool {
    matches!(c, '\u{2E80}'..='\u{312F}' | '\u{3190}'..='\u{A4CF}' | '\u{F900}'..='\u{FAFF}' | '\u{FE30}'..='\u{FE4F}' | '\u{FF00}'..='\u{FF9F}' | '\u{20000}'..='\u{3FFFD}')
}

/// Whether this computer writes 2:30 PM.
fn twelve() -> bool {
    let clock = crate::platform::clock();
    // On Linux it may be the name of a country.
    clock == "12" || ["-US", "-CA", "-AU", "-NZ", "-IN", "-PH"].iter().any(|c| clock.ends_with(c))
}

/// A file name for a meeting that every system accepts.
pub fn file_name(title: &str, started: u64) -> String {
    let when: chrono::DateTime<chrono::Local> = chrono::DateTime::from_timestamp_millis(started as i64).unwrap_or_default().into();
    let title: String = title.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { ' ' } else { c }).collect();
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    format!("{} {}", when.format("%Y-%m-%d"), title.trim_matches(['.', ' '])).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::super::{
        summary::{Action, Point, Topic},
        transcribe::{Line, Speaker},
    };
    use super::*;

    #[test]
    fn writes_documents() {
        let point = |t: &str| Point { text: t.into(), refs: vec![0], ..Default::default() };
        let summary = Summary {
            overview: "Kısaca <b>.".into(),
            topics: vec![Topic { title: "Çıkış".into(), points: vec![point("29 Ocak.")] }],
            decisions: vec![point("Ertelendi.")],
            actions: vec![
                Action { task: "E-posta at".into(), owner: Some("Selin".into()), due: Some("cuma".into()), ..Default::default() },
                Action { task: "Bitti".into(), done: true, ..Default::default() },
            ],
            language: "tr".into(),
            ..Default::default()
        };
        let line = |speaker, text: &str, start| Line { speaker, text: text.into(), start, ..Default::default() };
        let transcript = Transcript {
            lines: vec![line(Some(1), "Merhaba.", 0.0), line(Some(1), "Başlayalım.", 3.0), line(None, "Evet.", 65.0)],
            speakers: vec![Speaker { id: 1, name: "Selin".into(), ..Default::default() }],
            ..Default::default()
        };
        let doc = Document { title: "Çıkış tarihi", started: 1_767_880_800_000, secs: 170.0, summary: Some(&summary), notes: "Bir\n\nİki", transcript: Some(&transcript), people: vec!["Selin".into()], me: "", translated: None };
        let md = doc.markdown();
        assert!(md.starts_with("# Çıkış tarihi\n\n*2026-01-0"), "{md}");
        assert!(md.contains(" · 3 min · Selin*"));
        assert!(md.contains("## Kararlar\n\n- Ertelendi.\n"));
        assert!(md.contains("- [ ] E-posta at · Selin · cuma\n- [x] Bitti\n"));
        assert!(md.contains("## Döküm\n\n**Selin** 00:00  \nMerhaba. Başlayalım.\n\n**?** 01:05  \nEvet.\n"));
        let html = doc.html();
        assert!(html.contains("<p>Kısaca &lt;b&gt;.</p>") && html.contains("<li><s>Bitti</s></li>"));
    }

    fn meeting(texts: &[&str], language: &str) -> (Summary, Transcript) {
        let point = |t: &str| Point { text: t.into(), ..Default::default() };
        let all = texts.join(" ");
        let action = |i: usize, done| Action { task: texts[i % texts.len()].into(), owner: Some("Me".into()), due: Some("16.01.2026".into()), done, ..Default::default() };
        let summary = Summary {
            overview: all.clone(),
            decisions: texts.iter().map(|t| point(t)).collect(),
            actions: vec![action(0, false), action(1, true), action(2, false)],
            topics: vec![Topic { title: texts[0].into(), points: vec![point(&all), point(texts[1])] }],
            questions: vec![point(texts[2])],
            language: language.into(),
            ..Default::default()
        };
        let lines = (0..24).map(|i| Line { speaker: [Some(1), Some(1), Some(2), None][i % 4], text: format!("{}{}", texts[i % texts.len()], if i % 5 == 0 { all.as_str() } else { "" }), start: i as f32 * 7.0, end: i as f32 * 7.0 + 6.5, ..Default::default() });
        let speakers = vec![Speaker { id: 1, me: true, ..Default::default() }, Speaker { id: 2, name: "Selin Öztürk".into(), ..Default::default() }];
        (summary, Transcript { lines: lines.collect(), speakers, ..Default::default() })
    }

    const TEXTS: &[(&str, [&str; 3])] = &[
        ("en", ["Moving the launch to the end of January.", "The office flat fixes “difficult” files → done ✓.", "Who tells the customers?"]),
        ("tr", ["Çıkış tarihi 29 Ocak’a ertelendi.", "Selin müşterilere İstanbul’dan yazacak, ığüşöç.", "Bütçeyi kim onaylıyor?"]),
        ("el", ["Η ημερομηνία κυκλοφορίας μετατέθηκε.", "Η Ελένη θα γράψει στους πελάτες.", "Ποιος εγκρίνει τον προϋπολογισμό;"]),
        ("ru", ["Дата выпуска перенесена на конец января.", "Анна напишет клиентам.", "Кто утверждает бюджет?"]),
        ("ar", ["تم تأجيل موعد الإطلاق إلى 29 يناير.", "ستكتب سلمى إلى العملاء عبر OpenAI غدًا.", "من يوافق على الميزانية؟"]),
        ("he", ["מועד ההשקה נדחה ל־29 בינואר.", "סלין תכתוב ללקוחות דרך Slack מחר.", "מי מאשר את התקציב?"]),
        ("hi", ["लॉन्च की तारीख 29 जनवरी तक बढ़ा दी गई है।", "सेलिन ग्राहकों को लिखेगी।", "बजट को कौन मंज़ूरी देता है?"]),
        ("th", ["เลื่อนกำหนดการเปิดตัวไปเป็นวันที่ยี่สิบเก้ามกราคม", "เซลินจะเขียนถึงลูกค้าทุกคนพรุ่งนี้เช้าก่อนการประชุม", "ใครเป็นคนอนุมัติงบประมาณ"]),
        ("zh", ["发布日期推迟到一月二十九日。", "塞林明天会用“电子邮件”通知所有客户，然后再开会。", "谁来批准预算？"]),
        ("ja", ["リリース日は1月29日に延期されました。", "セリンさんが明日、お客様にメールを送ります。", "予算は誰が承認しますか？"]),
        ("ko", ["출시일이 1월 29일로 연기되었습니다.", "셀린이 내일 고객들에게 이메일을 보냅니다.", "예산은 누가 승인합니까?"]),
        ("xx", ["Emoji 🎉👩‍💻🇹🇷 and\0 broken\u{1b}[0m \u{FFFF}characters\u{FFFE}.", "e\u{301}\u{301}\u{301} \u{202E}turned\u{202C} \u{E000}", "𓀀 𝕏 ꧁"]),
    ];

    /// With `OD_SAVE` the files stay there, to look at them.
    fn keep(name: &str, end: End, bytes: &[u8]) {
        if let Ok(dir) = std::env::var("OD_SAVE") {
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.{}", end.ext())), bytes).unwrap();
        }
    }

    #[test]
    fn export_writes_every_language() {
        for (language, texts) in TEXTS {
            let (summary, transcript) = meeting(texts, language);
            let doc = Document { title: texts[0], started: 1_767_880_800_000, secs: 4170.0, summary: Some(&summary), notes: texts[1], transcript: Some(&transcript), people: vec!["Me".into(), "Selin Öztürk".into()], me: "Burak", translated: None };
            for end in [End::Pdf, End::Docx, End::Txt, End::Md, End::Srt, End::Vtt] {
                let file = doc.file(end, Parts::ALL).unwrap();
                keep(language, end, &file);
                match end {
                    End::Pdf => assert!(file.starts_with(b"%PDF-") && file.len() < 3_000_000, "{language}: {}", file.len()),
                    End::Docx => assert!(file.starts_with(b"PK")),
                    _ => {
                        let text = String::from_utf8(file).unwrap();
                        assert!(text.contains("Burak") && !text.contains("Me:") && !text.contains(['\0', '\u{1b}', '\u{FFFF}']), "{text}");
                    }
                }
            }
        }
    }

    #[test]
    fn export_leaves_out_what_is_not_wanted() {
        let (summary, mut transcript) = meeting(&TEXTS[1].1, "tr");
        transcript.lines[2].text = String::new();
        let translated: Vec<String> = (0..24).map(|i| format!("Line {i}.")).collect();
        let doc = Document { title: "Çıkış", started: 1_767_880_800_000, secs: 3600.0, summary: Some(&summary), notes: "My notes", transcript: Some(&transcript), people: vec!["Me".into()], me: "", translated: None };
        let text = |doc: &Document, parts| String::from_utf8(doc.file(End::Txt, parts).unwrap()).unwrap();
        let none = Parts { summary: false, transcript: false, notes: false, names: false, times: false };
        assert_eq!(text(&doc, none).lines().count(), 2);
        assert!(text(&doc, none).contains(" · 1 h · Me"));
        assert!(text(&doc, Parts { notes: true, ..none }).ends_with("\n\nNOTLAR\n\nMy notes\n"));
        let only = text(&Document { translated: Some(&translated), ..Document { people: vec!["Me".into()], ..doc } }, Parts { transcript: true, ..none });
        assert!(!only.contains("Me") && only.contains("\n\nLine 0. Line 1.\n\nLine 2.\n\nLine 3.\n\n"), "{only}");
    }

    #[test]
    fn export_writes_empty_meetings() {
        let nothing = Transcript::default();
        for transcript in [None, Some(&nothing)] {
            for title in ["", "  \0 ", "Meeting"] {
                let doc = Document { title, started: 0, secs: 0.0, summary: None, notes: " \n", transcript, people: vec![], me: "", translated: None };
                for end in [End::Pdf, End::Docx, End::Txt, End::Md, End::Srt, End::Vtt] {
                    doc.file(end, Parts::ALL).unwrap();
                }
                assert!(doc.file(End::Mp3, Parts::ALL).is_err());
            }
        }
    }

    #[test]
    fn export_is_quick() {
        let said = "So what I would suggest is that we look at the numbers of the last quarter first, and then decide whether the launch can stay where it is. ";
        let line = |i: usize| Line { speaker: Some((i / 4 % 3) as u32), text: said.repeat(i % 3 + 1), start: i as f32 * 5.0, end: i as f32 * 5.0 + 4.8, ..Default::default() };
        let speakers = (0..3).map(|id| Speaker { id, name: ["Ada", "Dr. Konstantinos Alexandros Papadopoulos-Winterbottom", ""][id as usize].into(), me: id == 2, ..Default::default() }).collect();
        let transcript = Transcript { lines: (0..2160).map(line).collect(), speakers, language: Some("en".into()), ..Default::default() };
        let doc = Document { title: "A long day", started: 1_767_880_800_000, secs: 10_800.0, summary: None, notes: "", transcript: Some(&transcript), people: vec!["Ada".into()], me: "Burak", translated: None };
        for end in [End::Pdf, End::Docx, End::Srt] {
            let begun = std::time::Instant::now();
            let file = doc.file(end, Parts::ALL).unwrap();
            println!("{end:?}: {:?}, {} bytes", begun.elapsed(), file.len());
            keep("long", end, &file);
            // Ten times as slow as it is without optimization, and still.
            assert!(begun.elapsed().as_secs() < 60);
        }
    }

    #[test]
    fn names_files() {
        let name = file_name("Q1: plan / budget?  ", 1_767_880_800_000);
        assert!(name.ends_with(" Q1 plan budget") && name.starts_with("2026-01-0"), "{name}");
    }
}

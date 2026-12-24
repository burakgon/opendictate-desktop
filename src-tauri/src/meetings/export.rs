//! A meeting as a document: Markdown for files and note apps, HTML for pasting into e-mails.

use super::{
    summary::{clock, Summary},
    transcribe::Transcript,
};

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
}

enum Block {
    Title(String),
    Heading(String),
    Text(String),
    Quiet(String),
    Items(Vec<String>),
    Tasks(Vec<(bool, String, String)>),
    /// Speaker, time, text.
    Speech(String, String, String),
}

impl Document<'_> {
    fn blocks(&self) -> Vec<Block> {
        let when: chrono::DateTime<chrono::Local> = chrono::DateTime::from_timestamp_millis(self.started as i64).unwrap_or_default().into();
        let mut about = vec![when.format("%Y-%m-%d %H:%M").to_string(), format!("{} min", ((self.secs / 60.0).round() as u32).max(1))];
        if !self.people.is_empty() {
            about.push(self.people.join(", "));
        }
        let mut out = vec![Block::Title(self.title.into()), Block::Quiet(about.join(" · "))];
        let h = headings(self.summary.map_or("en", |s| &s.language));
        let texts = |points: &[super::summary::Point]| Block::Items(points.iter().map(|p| p.text.clone()).collect());
        if let Some(s) = self.summary {
            out.push(Block::Text(s.overview.clone()));
            if !s.decisions.is_empty() {
                out.extend([Block::Heading(h.decisions.into()), texts(&s.decisions)]);
            }
            if !s.actions.is_empty() {
                let task = |a: &super::summary::Action| {
                    let who: Vec<&str> = [&a.owner, &a.due].into_iter().filter_map(|v| v.as_deref()).collect();
                    (a.done, a.task.clone(), who.join(" · "))
                };
                out.extend([Block::Heading(h.actions.into()), Block::Tasks(s.actions.iter().map(task).collect())]);
            }
            for t in &s.topics {
                out.extend([Block::Heading(t.title.clone()), texts(&t.points)]);
            }
            if !s.questions.is_empty() {
                out.extend([Block::Heading(h.questions.into()), texts(&s.questions)]);
            }
        }
        if !self.notes.trim().is_empty() {
            out.push(Block::Heading(h.notes.into()));
            out.extend(self.notes.trim().split("\n\n").map(|p| Block::Text(p.trim().into())));
        }
        if let Some(t) = self.transcript {
            out.push(Block::Heading(h.transcript.into()));
            let labels = t.labels();
            let mut last: Option<Option<u32>> = None;
            for l in &t.lines {
                let person = l.speaker.and_then(|s| t.person(s)).map(|p| p.id);
                match out.last_mut() {
                    Some(Block::Speech(_, _, text)) if last == Some(person) => {
                        text.push(' ');
                        text.push_str(&l.text);
                    }
                    _ => {
                        let who = person.and_then(|p| labels.get(&p).cloned()).unwrap_or_else(|| "?".into());
                        out.push(Block::Speech(who, clock(l.start), l.text.clone()));
                    }
                }
                last = Some(person);
            }
        }
        out
    }

    pub fn markdown(&self) -> String {
        let mut out = String::new();
        for b in self.blocks() {
            out += &match b {
                Block::Title(t) => format!("# {t}\n\n"),
                Block::Heading(t) => format!("## {t}\n\n"),
                Block::Text(t) => format!("{t}\n\n"),
                Block::Quiet(t) => format!("*{t}*\n\n"),
                Block::Items(items) => items.iter().map(|i| format!("- {i}\n")).collect::<String>() + "\n",
                Block::Tasks(tasks) => {
                    let line = |(done, task, who): &(bool, String, String)| {
                        let who = if who.is_empty() { String::new() } else { format!(" · {who}") };
                        format!("- [{}] {task}{who}\n", if *done { "x" } else { " " })
                    };
                    tasks.iter().map(line).collect::<String>() + "\n"
                }
                Block::Speech(who, at, text) => format!("**{who}** {at}  \n{text}\n\n"),
            };
        }
        out.trim_end().to_string() + "\n"
    }

    pub fn html(&self) -> String {
        let e = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\n', "<br>");
        let mut out = String::from("<meta charset=\"utf-8\">");
        for b in self.blocks() {
            out += &match b {
                Block::Title(t) => format!("<h2>{}</h2>", e(&t)),
                Block::Heading(t) => format!("<h3>{}</h3>", e(&t)),
                Block::Text(t) => format!("<p>{}</p>", e(&t)),
                Block::Quiet(t) => format!("<p><em>{}</em></p>", e(&t)),
                Block::Items(items) => format!("<ul>{}</ul>", items.iter().map(|i| format!("<li>{}</li>", e(i))).collect::<String>()),
                Block::Tasks(tasks) => {
                    let item = |(done, task, who): &(bool, String, String)| {
                        let task = if *done { format!("<s>{}</s>", e(task)) } else { e(task) };
                        let who = if who.is_empty() { String::new() } else { format!(" · <strong>{}</strong>", e(who)) };
                        format!("<li>{task}{who}</li>")
                    };
                    format!("<ul>{}</ul>", tasks.iter().map(item).collect::<String>())
                }
                Block::Speech(who, at, text) => format!("<p><strong>{}</strong> {at}<br>{}</p>", e(&who), e(&text)),
            };
        }
        out
    }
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
        let doc = Document { title: "Çıkış tarihi", started: 1_767_880_800_000, secs: 170.0, summary: Some(&summary), notes: "Bir\n\nİki", transcript: Some(&transcript), people: vec!["Selin".into()] };
        let md = doc.markdown();
        assert!(md.starts_with("# Çıkış tarihi\n\n*2026-01-0"), "{md}");
        assert!(md.contains(" · 3 min · Selin*"));
        assert!(md.contains("## Kararlar\n\n- Ertelendi.\n"));
        assert!(md.contains("- [ ] E-posta at · Selin · cuma\n- [x] Bitti\n"));
        assert!(md.contains("## Döküm\n\n**Selin** 00:00  \nMerhaba. Başlayalım.\n\n**?** 01:05  \nEvet.\n"));
        let html = doc.html();
        assert!(html.contains("<p>Kısaca &lt;b&gt;.</p>") && html.contains("<li><s>Bitti</s></li>"));
    }

    #[test]
    fn names_files() {
        let name = file_name("Q1: plan / budget?  ", 1_767_880_800_000);
        assert!(name.ends_with(" Q1 plan budget") && name.starts_with("2026-01-0"), "{name}");
    }
}

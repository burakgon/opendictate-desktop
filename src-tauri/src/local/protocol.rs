//! What OpenDictate and its engine say to each other: a line of JSON at a time. After a request
//! with sound come its samples, 16 bits each, at 16 kHz.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The engine's own lines begin with this: libraries may write to the standard output as well.
pub const MARK: char = '\u{1}';
/// Keeps to the processor: the graphics chip's driver has brought the engine down.
pub const NO_GPU: &str = "--no-gpu";
/// Leaves room for everything else the computer is doing.
pub const GENTLE: &str = "--gentle";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    /// Say what there is to run models on.
    Look,
    /// Get a model ready, so that what comes next begins at once.
    Open {
        model: PathBuf,
        /// Find out how long it takes, too.
        measure: bool,
    },
    /// Write down what is said.
    Hear {
        model: PathBuf,
        samples: usize,
        language: Option<String>,
        /// Names and terms to listen for.
        terms: Vec<String>,
        /// Say when it was said, too.
        times: bool,
    },
    /// Tell the voices apart.
    Voices { model: PathBuf, samples: usize },
    /// Nobody is waiting for the answer to this request any more.
    Forget { request: u64 },
}

impl Ask {
    /// How many samples follow the line.
    pub fn samples(&self) -> usize {
        match self {
            Ask::Hear { samples, .. } | Ask::Voices { samples, .. } => *samples,
            Ask::Look | Ask::Open { .. } | Ask::Forget { .. } => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub ask: Ask,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub id: u64,
    pub reply: Reply,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Chip(Chip),
    /// The model is ready.
    Open {
        chip: Chip,
        /// How long it takes to write down a few seconds.
        secs: Option<f32>,
    },
    Heard(Text),
    Voices(Vec<Turn>),
    Failed { why: Why, text: String },
}

/// What models run on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chip {
    pub name: String,
    /// Large models are quick on it.
    pub strong: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The file isn't there, or it isn't a model.
    Model,
    /// The model doesn't know the language.
    Language,
    Memory,
    Forgotten,
    Other,
}

/// What was said. Times are seconds from the start of the sound.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    /// A few sentences at a time.
    pub parts: Vec<Part>,
    /// Empty unless the model can tell when every single word was said.
    pub words: Vec<Part>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub start: f32,
    pub end: f32,
    pub text: String,
}

/// Somebody speaks. The number means the same person throughout one answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub start: f32,
    pub end: f32,
    pub voice: u32,
}

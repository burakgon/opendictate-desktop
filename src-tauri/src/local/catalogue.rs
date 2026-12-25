//! The speech models OpenDictate offers to run on this computer. Few, and each for a reason.
//!
//! They were converted for transcribe.cpp by its makers, who also measured how many mistakes
//! each of them makes in which language, and are kept at Hugging Face. The checksum makes sure
//! that what arrives is what was tried here.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Writes down what is said.
    Speech,
    /// Tells the voices in a meeting apart.
    Voices,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Model {
    pub id: &'static str,
    pub kind: Kind,
    pub name: &'static str,
    /// Who made it, and under which licence.
    pub by: &'static str,
    pub licence: &'static str,
    /// ISO-639-1 codes, separated by spaces.
    pub languages: &'static str,
    /// Knows names and terms to listen for.
    pub terms: bool,
    /// Where it is, at one certain version.
    pub place: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

const WHISPER: &str = "af am ar as az ba be bg bn bo br bs ca cs cy da de el en es et eu fa fi fo fr gl gu ha haw he hi hr ht hu hy id is it ja jv ka kk km kn ko la lb ln lo lt lv mg mi mk ml mn mr ms mt my ne nl nn no oc pa pl ps pt ro ru sa sd si sk sl sn so sq sr su sv sw ta te tg th tk tl tr tt uk ur uz vi yi yo zh";

pub const MODELS: &[Model] = &[
    Model {
        id: "whisper-large-v3-turbo",
        kind: Kind::Speech,
        name: "Whisper Large v3 Turbo",
        by: "OpenAI",
        licence: "MIT",
        languages: WHISPER,
        terms: true,
        place: "whisper-large-v3-turbo-gguf/resolve/18ada752005f5fddef499256f9a458d0b37a203a",
        file: "whisper-large-v3-turbo-Q5_K_M.gguf",
        size: 619_628_096,
        sha256: "06fc9923c09fb3ae878ea12c34d1be3ed18fad039ab14b4b045c7b6c40af56b2",
    },
    Model {
        id: "cohere-transcribe-2-nano",
        kind: Kind::Speech,
        name: "Cohere Transcribe 2 Nano",
        by: "Cohere",
        licence: "Apache 2.0",
        languages: "ar de el en es fr it ja ko nl pl pt vi zh",
        terms: false,
        place: "cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11",
        file: "cohere-transcribe-2.0-nano-Q5_K_M.gguf",
        size: 385_788_960,
        sha256: "b4777c482d026ef4f9b9df26692e41abf0a214cf4324ebbee86756e97c16286f",
    },
    Model {
        id: "parakeet-ultra",
        kind: Kind::Speech,
        name: "Parakeet Ultra",
        by: "Moondream and NVIDIA",
        licence: "CC BY 4.0",
        languages: "bg cs da de el en es et fi fr hr hu it lt lv mt nl pl pt ro ru sk sl sv uk",
        terms: true,
        place: "parakeet-ultra-gguf/resolve/a1539be1b849ea7463b88343e5277b373d0c4ea9",
        file: "parakeet-ultra-Q5_K_M.gguf",
        size: 549_800_864,
        sha256: "f6e3d8172547a3bb468e92ff395696e6d2e0371a9e52690a27741b4e8561c997",
    },
    Model {
        id: "whisper-small",
        kind: Kind::Speech,
        name: "Whisper Small",
        by: "OpenAI",
        licence: "Apache 2.0",
        languages: WHISPER,
        terms: true,
        place: "whisper-small-gguf/resolve/4afdc7942ecf1997f359deae48a63506b062eac4",
        file: "whisper-small-Q8_0.gguf",
        size: 269_751_136,
        sha256: "9b9c8811bbcc82a7766f0fb0925614bdacb0923b2cc630daeac17108b655b860",
    },
    Model {
        id: "whisper-large-v3",
        kind: Kind::Speech,
        name: "Whisper Large v3",
        by: "OpenAI",
        licence: "Apache 2.0",
        languages: WHISPER,
        terms: true,
        place: "whisper-large-v3-gguf/resolve/274ad1d1cf680b7ee53cc70f78461394cd3a344b",
        file: "whisper-large-v3-Q5_K_M.gguf",
        size: 1_161_143_008,
        sha256: "6053d0fd69a0fd48b8fea5ea7a52b9e0cde389343566fa30e453a1b2b258dc38",
    },
    Model {
        id: "nemotron-3-diarization",
        kind: Kind::Voices,
        name: "Nemotron 3 Diarization",
        by: "NVIDIA",
        licence: "OpenMDW 1.1",
        languages: "",
        terms: false,
        place: "Nemotron-3-Diarization-gguf/resolve/dfb4385f5adcd8a108821404b787dbf3835b4590",
        file: "Nemotron-3-Diarization-Q8_0.gguf",
        size: 108_664_384,
        sha256: "8bb6dbb3de10c94f2b413e83e0219f6a7c4a86e3a9be3074e2b46e17b9770028",
    },
];

/// The one that tells voices apart.
pub const VOICES: &str = "nemotron-3-diarization";

impl Model {
    pub fn find(id: &str) -> Option<&'static Model> {
        MODELS.iter().find(|m| m.id == id)
    }

    pub fn url(&self) -> String {
        format!("https://huggingface.co/handy-computer/{}/{}", self.place, self.file)
    }

    /// Whether it can write down a language, given by its ISO-639-1 code.
    pub fn knows(&self, language: &str) -> bool {
        let same = |a: &str, b: &str| a == b || matches!((a, b), ("no", "nb" | "nn") | ("tl", "fil") | ("he", "iw"));
        self.languages.split(' ').any(|l| same(l, language))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_every_model_completely() {
        for (i, m) in MODELS.iter().enumerate() {
            assert!(MODELS[i + 1..].iter().all(|o| o.id != m.id && o.file != m.file), "{} is there twice", m.id);
            assert!(m.sha256.len() == 64 && m.sha256.bytes().all(|b| b.is_ascii_hexdigit()), "{}", m.id);
            // A certain version, never whatever is there at the moment.
            let version = m.place.rsplit('/').next().unwrap();
            assert!(version.len() == 40 && version.bytes().all(|b| b.is_ascii_hexdigit()), "{}", m.place);
            assert!(m.url().ends_with(".gguf"));
            assert_eq!(m.kind == Kind::Speech, !m.languages.is_empty(), "{}", m.id);
        }
        assert_eq!(Model::find(VOICES).unwrap().kind, Kind::Voices);
    }

    #[test]
    fn knows_languages() {
        let model = |id| Model::find(id).unwrap();
        assert!(model("whisper-large-v3-turbo").knows("tr") && model("whisper-small").knows("nb"));
        assert!(!model("parakeet-ultra").knows("tr") && !model("cohere-transcribe-2-nano").knows("tr"));
    }
}

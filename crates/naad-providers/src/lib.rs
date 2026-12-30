pub mod llm;
pub mod notifier;
pub mod registry;
pub mod stt;

pub use llm::{extract_task_phrases, HeuristicLlm, LanguageModel, OllamaLlm};
pub use notifier::{DesktopNotifier, LogNotifier, Notifier};
pub use registry::{ProviderHealth, ProviderRegistry};
#[cfg(feature = "tinyasr")]
pub use stt::TinyasrStt;
pub use stt::{
    resolve_provider_path, EchoStt, SpeechToText, TranscribeInput, TranscribeOutput,
    UnavailableStt, WhisperCliStt,
};

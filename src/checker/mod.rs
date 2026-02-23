pub mod language;
pub mod french;
pub mod engine;

pub use engine::{SpellChecker, Correction, CorrectionType, CheckRequest, CheckResponse};
pub use french::French;

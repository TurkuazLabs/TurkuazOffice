// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-presentation/src/lib.rs
// Amac: Presentation public API sinirini tanimlar
// Modul - FileType: Library - Rust
// Version: 0.1.0
// Aciklama: Stable slide ID, text element ve revision guarded mutation
// Bagimli Oldugu Katman: Model -> Service

mod model;
mod service;

pub use model::{ElementId, Presentation, SceneRect, Slide, SlideId, SlideSize, TextElement};
pub use service::PresentationError;

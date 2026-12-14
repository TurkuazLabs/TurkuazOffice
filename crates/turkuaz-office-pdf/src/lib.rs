// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/lib.rs
// Amac: PDF ingress public API sinirini tanimlar
// Modul - FileType: Library - Rust
// Version: 0.2.0
// Aciklama: PDF envelope preflight; parser veya renderer degildir
// Bagimli Oldugu Katman: Service -> Model

mod config;
mod model;
mod service;
mod xref;

pub use config::{MAX_CLASSIC_XREF_ENTRIES, MAX_PDF_INPUT_BYTES};
pub use model::{
    ClassicXrefEntry, ClassicXrefEntryKind, ClassicXrefTable, PdfEnvelope, PdfHeaderVersion,
};
pub use service::{PdfInputError, read_pdf_envelope};

pub use xref::{ClassicXrefError, read_classic_xref};

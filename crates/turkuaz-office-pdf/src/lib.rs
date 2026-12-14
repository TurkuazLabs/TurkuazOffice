// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/lib.rs
// Amac: PDF ingress public API sinirini tanimlar
// Modul - FileType: Library - Rust
// Version: 0.3.0
// Aciklama: PDF envelope preflight; parser veya renderer degildir
// Bagimli Oldugu Katman: Service -> Model

mod config;
mod model;
mod object_header;
mod service;
mod xref;

pub use config::{MAX_CLASSIC_XREF_ENTRIES, MAX_OBJECT_HEADER_BYTES, MAX_PDF_INPUT_BYTES};
pub use model::{
    ClassicObjectHeader, ClassicXrefEntry, ClassicXrefEntryKind, ClassicXrefTable, PdfEnvelope,
    PdfHeaderVersion,
};
pub use object_header::{ClassicObjectHeaderError, read_classic_object_headers};
pub use service::{PdfInputError, read_pdf_envelope};
pub use xref::{ClassicXrefError, read_classic_xref};

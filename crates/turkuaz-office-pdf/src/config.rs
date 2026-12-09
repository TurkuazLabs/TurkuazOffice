// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/config.rs
// Amac: PDF ingress limitlerini tanimlar
// Modul - FileType: Config - Rust
// Version: 0.1.0
// Aciklama: Strict header/trailer ve bounded read kontrati
// Bagimli Oldugu Katman: Config

pub const MAX_PDF_INPUT_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const MAX_TRAILER_BYTES: usize = 1024;
pub(crate) const PDF_HEADER: &[u8] = b"%PDF-";
pub(crate) const START_XREF: &[u8] = b"startxref";
pub(crate) const END_MARKER: &[u8] = b"%%EOF";

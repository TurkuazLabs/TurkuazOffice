// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/model.rs
// Amac: PDF preflight read modelini tanimlar
// Modul - FileType: Model - Rust
// Version: 0.1.0
// Aciklama: Immutable bytes ve syntax envelope metadata
// Bagimli Oldugu Katman: Model

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfHeaderVersion {
    V1(u8),
    V2_0,
}

/// An envelope that passed the strict ingress profile, not a validated PDF.
#[derive(Debug, PartialEq, Eq)]
pub struct PdfEnvelope {
    pub(crate) bytes: Vec<u8>,
    pub(crate) version: PdfHeaderVersion,
    pub(crate) start_xref: usize,
}

impl PdfEnvelope {
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn header_version(&self) -> PdfHeaderVersion {
        self.version
    }

    #[must_use]
    pub fn start_xref(&self) -> usize {
        self.start_xref
    }
}

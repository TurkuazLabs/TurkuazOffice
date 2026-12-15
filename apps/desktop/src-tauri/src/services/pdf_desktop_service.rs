// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/pdf_desktop_service.rs
// Amac: Salt okunur PDF goruntuleme oturumunu ve PNG onizlemeyi yonetir
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Transactional document open, page bounds and canonical preview
// Bagimli Oldugu Katman: Service -> PDF domain

use std::io::Read;

use turkuaz_office_pdf::{
    ClassicPageTreeError, ClassicRasterError, PdfEnvelope, PdfInputError, PngEncodeError,
    encode_raster_png, rasterize_classic_antialiased_page, rasterize_classic_path_page,
    read_classic_page_layout, read_pdf_envelope,
};

const PREVIEW_DPI: f64 = 72.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfDesktopError {
    NoDocument,
    EmptyDocument,
    PageOutOfRange,
    Input(PdfInputError),
    Layout(ClassicPageTreeError),
    Raster(ClassicRasterError),
    Png(PngEncodeError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdfDesktopDocument {
    pub page_count: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PdfDesktopPreview {
    pub page_index: u32,
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
}

struct Session {
    envelope: PdfEnvelope,
    document: PdfDesktopDocument,
}

/// One read-only snapshot per viewer. Rendering does not access disk.
#[derive(Default)]
pub struct PdfDesktopService {
    session: Option<Session>,
}

impl PdfDesktopService {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    // @dev-id TO-PDF-DESKTOP-001
    /// Replace the current snapshot only after bounded ingress and page-layout
    /// validation. Opening a document does not imply every page is renderable.
    ///
    /// # Errors
    /// Returns ingress/layout failures or an empty document; retains old state.
    pub fn open(&mut self, reader: impl Read) -> Result<PdfDesktopDocument, PdfDesktopError> {
        let envelope = read_pdf_envelope(reader).map_err(PdfDesktopError::Input)?;
        let layout = read_classic_page_layout(&envelope).map_err(PdfDesktopError::Layout)?;
        if layout.tree.page_count == 0 {
            return Err(PdfDesktopError::EmptyDocument);
        }
        let document = PdfDesktopDocument {
            page_count: layout.tree.page_count,
        };
        self.session = Some(Session { envelope, document });
        Ok(document)
    }

    #[must_use]
    pub fn document(&self) -> Option<PdfDesktopDocument> {
        self.session.as_ref().map(|session| session.document)
    }

    pub fn close(&mut self) {
        self.session = None;
    }

    /// Render a zero-based page at 72 DPI and requested zoom.
    /// The PNG can be used for preview or explicit export by a caller.
    ///
    /// # Errors
    /// Rejects missing sessions, invalid indices, unsupported page content,
    /// invalid zoom, raster resource limits and PNG encoding failures.
    pub fn preview(
        &self,
        page_index: u32,
        zoom: f64,
        antialias: bool,
    ) -> Result<PdfDesktopPreview, PdfDesktopError> {
        let session = self.session.as_ref().ok_or(PdfDesktopError::NoDocument)?;
        if page_index >= session.document.page_count {
            return Err(PdfDesktopError::PageOutOfRange);
        }
        let index = usize::try_from(page_index).map_err(|_| PdfDesktopError::PageOutOfRange)?;
        let page = if antialias {
            rasterize_classic_antialiased_page(&session.envelope, index, PREVIEW_DPI, zoom)
        } else {
            rasterize_classic_path_page(&session.envelope, index, PREVIEW_DPI, zoom)
        }
        .map_err(PdfDesktopError::Raster)?;
        let (width, height) = page.dimensions();
        let png = encode_raster_png(&page).map_err(PdfDesktopError::Png)?;
        Ok(PdfDesktopPreview {
            page_index,
            width,
            height,
            png,
        })
    }
}

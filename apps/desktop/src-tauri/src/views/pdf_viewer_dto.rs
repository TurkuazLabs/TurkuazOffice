// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/views/pdf_viewer_dto.rs
// Amac: PDF goruntuleyici durumunu ve hatalarini IPC kontratina map eder
// Modul - FileType: View - Rust
// Version: 0.1.0
// Aciklama: Stable camelCase metadata and redacted error codes
// Bagimli Oldugu Katman: View -> Service

use serde::Serialize;

use crate::config::constants::{
    ERROR_PDF_VIEWER_FILE_READ, ERROR_PDF_VIEWER_INVALID, ERROR_PDF_VIEWER_NO_DOCUMENT,
    ERROR_PDF_VIEWER_PAGE_RANGE, ERROR_PDF_VIEWER_PNG, ERROR_PDF_VIEWER_RENDER,
};
use crate::services::pdf_desktop_service::{PdfDesktopDocument, PdfDesktopError};
use crate::tools::pdf_open_dialog_tool::PdfOpenError;
use crate::views::error_dto::DesktopErrorDto;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDocumentDto {
    pub page_count: u32,
}

impl From<PdfDesktopDocument> for PdfDocumentDto {
    fn from(document: PdfDesktopDocument) -> Self {
        Self {
            page_count: document.page_count,
        }
    }
}

impl From<PdfDesktopError> for DesktopErrorDto {
    fn from(error: PdfDesktopError) -> Self {
        let code = match error {
            PdfDesktopError::NoDocument => ERROR_PDF_VIEWER_NO_DOCUMENT,
            PdfDesktopError::PageOutOfRange => ERROR_PDF_VIEWER_PAGE_RANGE,
            PdfDesktopError::Input(_) | PdfDesktopError::Layout(_) | PdfDesktopError::EmptyDocument => {
                ERROR_PDF_VIEWER_INVALID
            }
            PdfDesktopError::Raster(_) => ERROR_PDF_VIEWER_RENDER,
            PdfDesktopError::Png(_) => ERROR_PDF_VIEWER_PNG,
        };
        Self::new(code)
    }
}

impl From<PdfOpenError> for DesktopErrorDto {
    fn from(_error: PdfOpenError) -> Self {
        Self::new(ERROR_PDF_VIEWER_FILE_READ)
    }
}

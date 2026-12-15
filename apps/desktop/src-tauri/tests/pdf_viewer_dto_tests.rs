// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/tests/pdf_viewer_dto_tests.rs
// Amac: PDF goruntuleyici hata ve metadata kontratini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Stable error codes and read-only document metadata
// Bagimli Oldugu Katman: Test -> View

use turkuaz_office_desktop_lib::services::pdf_desktop_service::{
    PdfDesktopDocument, PdfDesktopError,
};
use turkuaz_office_desktop_lib::tools::pdf_open_dialog_tool::PdfOpenError;
use turkuaz_office_desktop_lib::views::{
    error_dto::DesktopErrorDto, pdf_viewer_dto::PdfDocumentDto,
};
use turkuaz_office_pdf::{ClassicRasterError, PdfInputError, PngEncodeError, RasterError};

#[test]
fn viewer_dto_preserves_page_count() {
    let dto = PdfDocumentDto::from(PdfDesktopDocument { page_count: 7 });
    assert_eq!(dto.page_count, 7);
}

#[test]
fn viewer_dto_uses_stable_redacted_errors() {
    for (error, expected) in [
        (PdfDesktopError::NoDocument, "pdf.no_document"),
        (PdfDesktopError::EmptyDocument, "pdf.invalid_or_unsupported"),
        (PdfDesktopError::PageOutOfRange, "pdf.page_out_of_range"),
        (
            PdfDesktopError::Input(PdfInputError::InvalidHeader),
            "pdf.invalid_or_unsupported",
        ),
        (
            PdfDesktopError::Raster(ClassicRasterError::Raster(RasterError::WorkLimit)),
            "pdf.render_failed",
        ),
        (
            PdfDesktopError::Png(PngEncodeError::OutputLimit),
            "pdf.png_failed",
        ),
    ] {
        assert_eq!(DesktopErrorDto::from(error).code, expected);
    }
    for error in [PdfOpenError::InvalidPath, PdfOpenError::ReadFailed] {
        assert_eq!(DesktopErrorDto::from(error).code, "pdf.file_read_failed");
    }
}

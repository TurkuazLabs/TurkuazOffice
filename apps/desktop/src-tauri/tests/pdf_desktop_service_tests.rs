// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/tests/pdf_desktop_service_tests.rs
// Amac: PDF goruntuleme oturumunun sinirlarini ve onizleme kontratini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Two-page navigation, zoom, transactional open and close
// Bagimli Oldugu Katman: Test -> Service

use std::fmt::Write;

use turkuaz_office_desktop_lib::services::pdf_desktop_service::{
    PdfDesktopError, PdfDesktopService,
};

fn fixture(second: &str) -> Vec<u8> {
    let first = "1 0 0 rg 0 0 4 6 re f";
    let stream = |content: &str| {
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
            content.len()
        )
    };
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_owned(),
        "<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] /MediaBox [0 0 4 6] >>\nendobj\n".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>\nendobj\n".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 3 2] /Contents 6 0 R >>\nendobj\n".to_owned(),
        stream(first),
        stream(second),
    ];
    let size = objects.len() + 1;
    let mut body = String::from("%PDF-1.7\n");
    let mut xref = format!("0 {size}\n0000000000 65535 f \n");
    for (index, object) in objects.iter().enumerate() {
        writeln!(xref, "{:010} 00000 n ", body.len()).unwrap();
        writeln!(body, "{} 0 obj", index + 1).unwrap();
        body.push_str(object);
    }
    let offset = body.len();
    write!(
        body,
        "xref\n{xref}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n"
    )
    .unwrap();
    body.into_bytes()
}

#[test]
fn pdf_preview_navigates_pages_and_preserves_dimensions_at_zoom() {
    let mut service = PdfDesktopService::new();
    let bytes = fixture("0 0 1 rg 0 0 3 2 re f");
    let document = service.open(bytes.as_slice()).unwrap();
    assert_eq!(document.page_count, 2);
    assert_eq!(service.document(), Some(document));
    let first = service.preview(0, 1.0, false).unwrap();
    let second = service.preview(1, 2.0, true).unwrap();
    assert_eq!((first.page_index, first.width, first.height), (0, 4, 6));
    assert_eq!((second.page_index, second.width, second.height), (1, 6, 4));
    for preview in [&first, &second] {
        assert_eq!(&preview.png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&preview.png[16..20], &preview.width.to_be_bytes());
        assert_eq!(&preview.png[20..24], &preview.height.to_be_bytes());
    }
    assert_eq!(service.preview(0, 1.0, false).unwrap(), first);
}

#[test]
fn pdf_preview_rejects_invalid_index_and_zoom_without_changing_session() {
    let mut service = PdfDesktopService::new();
    let bytes = fixture("");
    let document = service.open(bytes.as_slice()).unwrap();
    assert_eq!(
        service.preview(2, 1.0, false),
        Err(PdfDesktopError::PageOutOfRange)
    );
    assert!(matches!(
        service.preview(0, f64::NAN, false),
        Err(PdfDesktopError::Raster(_))
    ));
    assert_eq!(service.document(), Some(document));
    assert!(service.preview(0, 1.0, false).is_ok());
}

#[test]
fn pdf_preview_failed_open_preserves_previous_snapshot_and_close_releases_it() {
    let mut service = PdfDesktopService::new();
    assert_eq!(
        service.preview(0, 1.0, false),
        Err(PdfDesktopError::NoDocument)
    );
    let bytes = fixture("");
    let document = service.open(bytes.as_slice()).unwrap();
    let first = service.preview(0, 1.0, false).unwrap();
    assert!(matches!(
        service.open(&b"invalid"[..]),
        Err(PdfDesktopError::Input(_))
    ));
    assert_eq!(service.document(), Some(document));
    assert_eq!(service.preview(0, 1.0, false).unwrap(), first);
    service.close();
    assert_eq!(service.document(), None);
    assert_eq!(
        service.preview(0, 1.0, false),
        Err(PdfDesktopError::NoDocument)
    );
}

#[test]
fn pdf_preview_unsupported_page_is_an_error_not_a_blank_success() {
    let mut service = PdfDesktopService::new();
    let bytes = fixture("BT /F1 12 Tf (Text) Tj ET");
    assert_eq!(service.open(bytes.as_slice()).unwrap().page_count, 2);
    assert!(matches!(
        service.preview(1, 1.0, false),
        Err(PdfDesktopError::Raster(_))
    ));
    assert!(service.preview(0, 1.0, false).is_ok());
}

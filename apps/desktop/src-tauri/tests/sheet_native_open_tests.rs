// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/tests/sheet_native_open_tests.rs
// Amac: Sheet backend native open ve hata izolasyonu
// Modul - Test Rust
// Version: 0.13.3
// Aciklama: Local TKO dosyasindan canonical belge yukleme
// Bagimli Oldugu Katman: Service -> Tool

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use turkuaz_office_desktop_lib::services::sheet_desktop_service::SheetDesktopService;
use turkuaz_office_desktop_lib::tools::file_lock_tool::FileLockTool;
use turkuaz_office_sheet::{
    InMemorySheetDocumentRepository, SequentialSheetIdTool, SheetService, SheetTkoPackageService,
};

#[test]
fn native_sheet_open_reads_file_and_preserves_existing_on_failure() {
    let token = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("sheet-open-{}-{token}", std::process::id()));
    fs::create_dir(&directory).expect("directory");
    let path = directory.join("workbook.tko");
    let mut source = SheetService::new(
        InMemorySheetDocumentRepository::new(),
        SequentialSheetIdTool::new(),
    );
    let document = source.create_document("Native Sheet");
    let bytes = SheetTkoPackageService::serialize(&document, "0.3.1").expect("serialize");
    fs::write(&path, bytes).expect("write");
    let mut desktop = SheetDesktopService::new();
    let (opened, resolved) = desktop
        .open_document(path.to_str().expect("path"))
        .expect("open");
    assert_eq!(opened.id, document.id.as_str());
    assert_eq!(opened.title, document.title);
    assert_eq!(opened.revision, document.revision);
    assert!(!resolved.is_empty());
    fs::write(&path, b"broken").expect("corrupt fixture");
    assert!(desktop.open_document(path.to_str().expect("path")).is_err());
    assert_eq!(
        desktop.get_document(&opened.id).expect("existing").revision,
        opened.revision
    );
    let corrupt = directory.join("corrupt.tko");
    fs::write(&corrupt, b"bad package").expect("fixture");
    assert!(
        desktop
            .open_document(corrupt.to_str().expect("path"))
            .is_err()
    );
    let mut lease = FileLockTool::acquire(&corrupt).expect("failed open released lease");
    FileLockTool::release(&mut lease).expect("release");
    let wrong = directory.join("workbook.txt");
    fs::write(&wrong, b"invalid").expect("fixture");
    assert!(
        desktop
            .open_document(wrong.to_str().expect("path"))
            .is_err()
    );
    drop(desktop);
    fs::remove_dir_all(directory).expect("cleanup");
}

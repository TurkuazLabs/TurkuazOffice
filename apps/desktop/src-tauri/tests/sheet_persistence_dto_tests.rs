// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/tests/sheet_persistence_dto_tests.rs
// Amac: Native Sheet persistence DTO ve error mapping kontrati
// Modul - Test Rust
// Version: 0.1.0
// Aciklama: Receipt warning flag ve stabil typed error code regression
// Bagimli Oldugu Katman: View -> Service

use turkuaz_office_desktop_lib::services::sheet_recovery_service::SheetRecoveryError;
use turkuaz_office_desktop_lib::services::sheet_storage_service::{
    SheetSaveReceipt, SheetStorageError,
};
use turkuaz_office_desktop_lib::tools::file_lock_tool::FileLockError;
use turkuaz_office_desktop_lib::views::error_dto::DesktopErrorDto;
use turkuaz_office_desktop_lib::views::sheet_dto::SheetSaveReceiptDto;
use turkuaz_office_sheet::SheetTkoPackageError;

#[test]
fn save_receipt_preserves_cleanup_and_lock_warnings() {
    let dto = SheetSaveReceiptDto::from(SheetSaveReceipt {
        path: "book.tko".to_owned(),
        revision: 12,
        lock_owned: true,
        previous_lock_released: false,
        recovery_cleared: false,
    });
    assert_eq!(dto.path, "book.tko");
    assert_eq!(dto.revision, 12);
    assert!(dto.lock_owned);
    assert!(!dto.previous_lock_released);
    assert!(!dto.recovery_cleared);
}

#[test]
fn persistence_errors_keep_distinct_sheet_codes() {
    assert_eq!(
        DesktopErrorDto::from(SheetStorageError::RevisionConflict).code,
        "sheet.revision_conflict"
    );
    assert_eq!(
        DesktopErrorDto::from(SheetStorageError::UnsavedChanges).code,
        "sheet.unsaved_changes"
    );
    assert_eq!(
        DesktopErrorDto::from(SheetStorageError::Lock(FileLockError::Locked)).code,
        "sheet.file_locked"
    );
    assert_eq!(
        DesktopErrorDto::from(SheetTkoPackageError::DocumentAlreadyLoaded).code,
        "sheet.document_already_loaded"
    );
    assert_eq!(
        DesktopErrorDto::from(SheetRecoveryError::ScanLimitExceeded).code,
        "sheet.recovery_scan_limit"
    );
}

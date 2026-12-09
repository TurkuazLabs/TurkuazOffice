// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/tests/sheet_native_save_tests.rs
// Amac: Sheet native save, revision ve overwrite korumasini dogrular
// Modul - Test Rust
// Version: 0.1.0
// Aciklama: Gercek temp dosyalarinda new/save, conflict ve lock regression
// Bagimli Oldugu Katman: Service -> Tool

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use turkuaz_office_desktop_lib::services::sheet_desktop_service::SheetDesktopService;
use turkuaz_office_desktop_lib::services::sheet_storage_service::SheetStorageError;
use turkuaz_office_desktop_lib::tools::file_lock_tool::{FileLockError, FileLockTool};
use turkuaz_office_sheet::SheetTkoPackageService;

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new() -> Self {
        let token = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("sheet-save-{}-{token}", std::process::id()));
        fs::create_dir(&path).expect("directory");
        Self(path)
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(path: &Path) -> &str {
    path.to_str().expect("path")
}

#[test]
fn save_new_and_update_preserve_native_content_and_revision() {
    let dir = TempDirectory::new();
    let path = dir.0.join("workbook.tko");
    let mut desktop = SheetDesktopService::new();
    let created = desktop.create_document();
    let worksheet = &created.worksheets[0].id;
    let updated = desktop
        .set_text(&created.id, worksheet, "A1", "Turkuaz")
        .expect("edit");
    assert_eq!(
        desktop.save_document(&created.id, created.revision, text(&path)),
        Err(SheetStorageError::RevisionConflict)
    );
    assert!(!path.exists());

    let first = desktop
        .save_document(&updated.id, updated.revision, text(&path))
        .expect("first save");
    assert!(first.lock_released);
    let bytes = fs::read(&path).expect("saved bytes");
    let restored = SheetTkoPackageService::deserialize(&bytes).expect("restore");
    assert_eq!(restored.id.as_str(), updated.id);
    assert_eq!(restored.revision, updated.revision);

    let next = desktop
        .set_number(&updated.id, worksheet, "B1", 25.5)
        .expect("edit");
    let saved = desktop
        .save_document(&next.id, next.revision, &first.path)
        .expect("update");
    assert!(saved.lock_released);
    assert_eq!(saved.revision, next.revision);
    let mut reopened = SheetDesktopService::new();
    let (view, _) = reopened.open_document(&saved.path).expect("reopen");
    assert_eq!(view, next);
}

#[test]
fn first_save_never_replaces_existing_destination() {
    let dir = TempDirectory::new();
    let path = dir.0.join("occupied.tko");
    let original = b"unrelated existing file";
    fs::write(&path, original).expect("fixture");
    let mut desktop = SheetDesktopService::new();
    let created = desktop.create_document();
    assert!(
        desktop
            .save_document(&created.id, created.revision, text(&path))
            .is_err()
    );
    assert_eq!(fs::read(&path).expect("original"), original);
    let lock = FileLockTool::lock_path(&path).expect("lock path");
    assert!(!lock.exists());
}

#[test]
fn saved_baseline_rejects_conflicts_and_unapproved_path_changes() {
    let dir = TempDirectory::new();
    let path = dir.0.join("workbook.tko");
    let other = dir.0.join("other.tko");
    let mut desktop = SheetDesktopService::new();
    let created = desktop.create_document();
    let saved = desktop
        .save_document(&created.id, created.revision, text(&path))
        .expect("save");
    assert_eq!(
        desktop.save_document(&created.id, created.revision, text(&other)),
        Err(SheetStorageError::SaveAsRequired)
    );
    assert!(!other.exists());
    let lease = FileLockTool::acquire(Path::new(&saved.path)).expect("other lock");
    assert_eq!(
        desktop.save_document(&created.id, created.revision, &saved.path),
        Err(SheetStorageError::Lock(FileLockError::Locked))
    );
    FileLockTool::release(&lease).expect("release");

    fs::write(&path, b"external edit").expect("edit");
    assert_eq!(
        desktop.save_document(&created.id, created.revision, &saved.path),
        Err(SheetStorageError::ExternalChangeConflict)
    );
    assert_eq!(fs::read(&path).expect("external bytes"), b"external edit");

    fs::remove_file(&path).expect("external delete");
    assert_eq!(
        desktop.save_document(&created.id, created.revision, &saved.path),
        Err(SheetStorageError::ExternalChangeConflict)
    );
    assert!(!path.exists());
}

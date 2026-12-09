// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/tests/sheet_native_save_tests.rs
// Amac: Sheet native save, revision ve overwrite korumasini dogrular
// Modul - Test Rust
// Version: 0.2.0
// Aciklama: Gercek temp dosyalarinda new/save, conflict ve lock regression
// Bagimli Oldugu Katman: Service -> Tool

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
        static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);
        let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "sheet-save-{}-{token}-{sequence}",
            std::process::id()
        ));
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
    assert!(first.lock_owned);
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
    assert!(saved.lock_owned);
    assert_eq!(saved.revision, next.revision);
    let mut reopened = SheetDesktopService::new();
    assert!(matches!(
        reopened.open_document(&saved.path),
        Err(SheetStorageError::Lock(FileLockError::Locked))
    ));
    desktop
        .close_document(&next.id, next.revision, false)
        .expect("close");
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
    assert_eq!(
        FileLockTool::acquire(Path::new(&saved.path)),
        Err(FileLockError::Locked)
    );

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

#[test]
fn save_as_preserves_source_and_switches_normal_save_baseline() {
    let dir = TempDirectory::new();
    let source = dir.0.join("source.tko");
    let target = dir.0.join("copy.tko");
    let mut desktop = SheetDesktopService::new();
    let created = desktop.create_document();
    let first = desktop
        .save_document(&created.id, created.revision, text(&source))
        .expect("first save");
    let original = fs::read(&source).expect("original");
    let worksheet = &created.worksheets[0].id;
    let changed = desktop
        .set_text(&created.id, worksheet, "A1", "Different")
        .expect("edit");

    let receipt = desktop
        .save_document_as(&changed.id, changed.revision, text(&target))
        .expect("save as");
    assert!(receipt.lock_owned);
    assert_eq!(receipt.revision, changed.revision);
    assert_eq!(fs::read(&source).expect("source unchanged"), original);
    assert!(receipt.previous_lock_released);
    let source_lease = FileLockTool::acquire(Path::new(&first.path)).expect("old lock released");
    FileLockTool::release(&source_lease).expect("release old");
    let mut reopened = SheetDesktopService::new();
    assert!(matches!(
        reopened.open_document(&receipt.path),
        Err(SheetStorageError::Lock(FileLockError::Locked))
    ));

    let next = desktop
        .set_number(&changed.id, worksheet, "B1", 42.0)
        .expect("edit copy");
    assert_eq!(
        desktop.save_document(&next.id, next.revision, &first.path),
        Err(SheetStorageError::SaveAsRequired)
    );
    desktop
        .save_document(&next.id, next.revision, &receipt.path)
        .expect("save active copy");
    assert_eq!(fs::read(&source).expect("source unchanged"), original);
    let bytes = fs::read(&target).expect("target bytes");
    let restored = SheetTkoPackageService::deserialize(&bytes).expect("restore");
    assert_eq!(restored.revision, next.revision);
    desktop
        .close_document(&next.id, next.revision, false)
        .expect("close copy");
    let (view, _) = reopened.open_document(&receipt.path).expect("reopen copy");
    assert_eq!(view, next);
}

#[test]
fn failed_save_as_preserves_active_path_and_existing_destination() {
    let dir = TempDirectory::new();
    let source = dir.0.join("source.tko");
    let target = dir.0.join("occupied.tko");
    let locked = dir.0.join("locked.tko");
    let mut desktop = SheetDesktopService::new();
    let created = desktop.create_document();
    let first = desktop
        .save_document(&created.id, created.revision, text(&source))
        .expect("first save");
    let original = fs::read(&source).expect("source");
    fs::write(&target, b"existing").expect("occupied target");
    let lease = FileLockTool::acquire(&locked).expect("target lock");
    assert_eq!(
        desktop.save_document_as(&created.id, created.revision, &first.path),
        Err(SheetStorageError::SaveAsSamePath)
    );
    assert_eq!(
        desktop.save_document_as(&created.id, created.revision + 1, text(&target)),
        Err(SheetStorageError::RevisionConflict)
    );
    assert_eq!(
        desktop.save_document_as(&created.id, created.revision, text(&locked)),
        Err(SheetStorageError::Lock(FileLockError::Locked))
    );
    FileLockTool::release(&lease).expect("release");
    assert!(
        desktop
            .save_document_as(&created.id, created.revision, text(&target))
            .is_err()
    );
    assert_eq!(fs::read(&target).expect("target unchanged"), b"existing");
    assert_eq!(fs::read(&source).expect("source unchanged"), original);
    assert!(!locked.exists());
    let updated = desktop
        .set_boolean(&created.id, &created.worksheets[0].id, "A1", true)
        .expect("edit");
    desktop
        .save_document(&updated.id, updated.revision, &first.path)
        .expect("original remains active");
    assert_eq!(fs::read(&target).expect("target unchanged"), b"existing");
}

#[test]
fn save_as_recovers_to_unused_path_after_external_source_change() {
    let dir = TempDirectory::new();
    let source = dir.0.join("source.tko");
    let target = dir.0.join("recovered.tko");
    let mut desktop = SheetDesktopService::new();
    let created = desktop.create_document();
    let first = desktop
        .save_document(&created.id, created.revision, text(&source))
        .expect("first save");
    fs::write(&source, b"external edit").expect("external modification");
    let changed = desktop
        .set_text(&created.id, &created.worksheets[0].id, "A1", "Recovery")
        .expect("local edit");
    assert_eq!(
        desktop.save_document(&changed.id, changed.revision, &first.path),
        Err(SheetStorageError::ExternalChangeConflict)
    );
    let saved = desktop
        .save_document_as(&changed.id, changed.revision, text(&target))
        .expect("recover to unused file");
    assert_eq!(
        fs::read(&source).expect("external source"),
        b"external edit"
    );
    desktop
        .close_document(&changed.id, changed.revision, false)
        .expect("close recovered");
    let mut reopened = SheetDesktopService::new();
    let (view, _) = reopened.open_document(&saved.path).expect("reopen");
    assert_eq!(view, changed);
}

#[test]
fn save_as_can_publish_a_previously_unsaved_document() {
    let dir = TempDirectory::new();
    let path = dir.0.join("new.tko");
    let mut desktop = SheetDesktopService::new();
    let document = desktop.create_document();
    let receipt = desktop
        .save_document_as(&document.id, document.revision, text(&path))
        .expect("save as new");
    assert_eq!(receipt.revision, document.revision);
    assert!(path.is_file());
    desktop
        .save_document(&document.id, document.revision, &receipt.path)
        .expect("normal save");
}

#[test]
fn close_requires_current_revision_and_explicit_discard_of_dirty_document() {
    let dir = TempDirectory::new();
    let path = dir.0.join("close.tko");
    let mut desktop = SheetDesktopService::new();
    let created = desktop.create_document();
    let saved = desktop
        .save_document(&created.id, created.revision, text(&path))
        .expect("save");
    let changed = desktop
        .set_boolean(&created.id, &created.worksheets[0].id, "A1", true)
        .expect("edit");
    assert_eq!(
        desktop.close_document(&created.id, created.revision, true),
        Err(SheetStorageError::RevisionConflict)
    );
    assert_eq!(
        desktop.close_document(&changed.id, changed.revision, false),
        Err(SheetStorageError::UnsavedChanges)
    );
    assert_eq!(
        FileLockTool::acquire(Path::new(&saved.path)),
        Err(FileLockError::Locked)
    );
    desktop
        .close_document(&changed.id, changed.revision, true)
        .expect("discard");
    assert!(desktop.get_document(&changed.id).is_err());
    let (reopened, _) = desktop.open_document(&saved.path).expect("reopen");
    assert_eq!(reopened, created);
}

#[test]
fn lost_lock_blocks_save_and_never_removes_replacement_owner() {
    let dir = TempDirectory::new();
    let path = dir.0.join("lease.tko");
    let mut desktop = SheetDesktopService::new();
    let document = desktop.create_document();
    let saved = desktop
        .save_document(&document.id, document.revision, text(&path))
        .expect("save");
    let lock = FileLockTool::lock_path(Path::new(&saved.path)).expect("lock path");
    let bytes = fs::read(&path).expect("original");
    fs::remove_file(&lock).expect("remove lease");
    assert_eq!(
        desktop.save_document(&document.id, document.revision, &saved.path),
        Err(SheetStorageError::Lock(FileLockError::Locked))
    );
    let other = FileLockTool::acquire(Path::new(&saved.path)).expect("replacement owner");
    assert_eq!(
        desktop.save_document(&document.id, document.revision, &saved.path),
        Err(SheetStorageError::Lock(FileLockError::Locked))
    );
    drop(desktop);
    FileLockTool::verify_owner(&other).expect("foreign lock preserved");
    assert_eq!(fs::read(&path).expect("unchanged"), bytes);
    FileLockTool::release(&other).expect("release");
}

#[test]
fn service_drop_releases_its_open_file_lease() {
    let dir = TempDirectory::new();
    let path = dir.0.join("drop.tko");
    let mut desktop = SheetDesktopService::new();
    let created = desktop.create_document();
    let saved = desktop
        .save_document(&created.id, created.revision, text(&path))
        .expect("save");
    drop(desktop);
    let lease = FileLockTool::acquire(Path::new(&saved.path)).expect("released");
    FileLockTool::release(&lease).expect("release");
}

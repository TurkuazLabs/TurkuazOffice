// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/tests/sheet_autosave_tests.rs
// Amac: Sheet autosave snapshot publication ve session isolation
// Modul - Test Rust
// Version: 0.1.0
// Aciklama: Gercek temp disk, dirty revision, no-op ve crash retention
// Bagimli Oldugu Katman: Service -> Tool

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use turkuaz_office_desktop_lib::services::sheet_desktop_service::SheetDesktopService;
use turkuaz_office_desktop_lib::services::sheet_recovery_service::SheetRecoveryError;
use turkuaz_office_desktop_lib::tools::recovery_metadata_tool::RecoveryMetadataTool;
use turkuaz_office_sheet::SheetTkoPackageService;

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new() -> Self {
        let token = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "sheet-autosave-{}-{token}-{sequence}",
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

fn count(root: &Path) -> usize {
    if root.is_dir() {
        fs::read_dir(root).expect("list").count()
    } else {
        0
    }
}

#[test]
fn autosave_preserves_source_and_only_publishes_changed_revisions() {
    let dir = TempDirectory::new();
    let root = dir.0.join("recovery");
    let path = dir.0.join("source.tko");
    let mut desktop = SheetDesktopService::with_recovery_root(root.clone());
    let created = desktop.create_document();
    assert_eq!(
        desktop.autosave_document(&created.id, created.revision),
        Ok(None)
    );
    let saved = desktop
        .save_document(&created.id, created.revision, text(&path))
        .expect("save");
    let original = fs::read(&path).expect("original");
    assert_eq!(
        desktop.autosave_document(&created.id, created.revision),
        Ok(None)
    );
    let edited = desktop
        .set_text(&created.id, &created.worksheets[0].id, "A1", "Recovery")
        .expect("edit");
    assert_eq!(
        desktop.autosave_document(&edited.id, created.revision),
        Err(SheetRecoveryError::RevisionConflict)
    );
    let first = desktop
        .autosave_document(&edited.id, edited.revision)
        .expect("tick")
        .expect("snapshot");
    assert_eq!(count(&root), 2);
    let package = root.join(format!("snapshot-{}.tko", first.snapshot_id));
    let sidecar = root.join(format!("snapshot-{}.yml", first.snapshot_id));
    let bytes = fs::read(&package).expect("package");
    let restored = SheetTkoPackageService::deserialize(&bytes).expect("decode");
    let metadata = RecoveryMetadataTool::deserialize(&fs::read(&sidecar).expect("sidecar"))
        .expect("metadata");
    assert_eq!(restored.id.as_str(), edited.id);
    assert_eq!(restored.revision, edited.revision);
    assert_eq!(metadata.document_id, edited.id);
    assert_eq!(metadata.source_path.as_deref(), Some(saved.path.as_str()));
    assert_eq!(metadata.persisted_revision, created.revision);
    assert_eq!(metadata.recovery_revision, edited.revision);
    assert_eq!(
        desktop.autosave_document(&edited.id, edited.revision),
        Ok(None)
    );

    let updated = desktop
        .set_number(&edited.id, &created.worksheets[0].id, "B1", 42.0)
        .expect("edit");
    let latest = desktop
        .autosave_document(&updated.id, updated.revision)
        .expect("tick")
        .expect("snapshot");
    assert!(latest.previous_snapshot_cleared);
    assert!(!package.exists());
    assert!(!sidecar.exists());
    assert_eq!(count(&root), 2);
    assert_eq!(fs::read(&path).expect("source unchanged"), original);
    let saved = desktop
        .save_document(&updated.id, updated.revision, &saved.path)
        .expect("explicit save");
    assert!(saved.recovery_cleared);
    assert_eq!(count(&root), 0);
}

#[test]
fn autosave_drop_retains_snapshot_and_other_session_cannot_clear_it() {
    let dir = TempDirectory::new();
    let root = dir.0.join("recovery");
    let mut first = SheetDesktopService::with_recovery_root(root.clone());
    let doc = first.create_document();
    let changed = first
        .set_boolean(&doc.id, &doc.worksheets[0].id, "A1", true)
        .expect("edit");
    let old = first
        .autosave_document(&changed.id, changed.revision)
        .expect("tick")
        .expect("snapshot");
    drop(first);
    assert_eq!(count(&root), 2);

    let mut second = SheetDesktopService::with_recovery_root(root.clone());
    let doc = second.create_document();
    let changed = second
        .set_text(&doc.id, &doc.worksheets[0].id, "A1", "Second")
        .expect("edit");
    second
        .autosave_document(&changed.id, changed.revision)
        .expect("tick")
        .expect("snapshot");
    assert_eq!(count(&root), 4);
    assert_eq!(
        second.close_document(&changed.id, changed.revision, true),
        Ok(true)
    );
    assert_eq!(count(&root), 2);
    assert!(
        root.join(format!("snapshot-{}.tko", old.snapshot_id))
            .exists()
    );
}

#[test]
fn failed_autosave_does_not_change_document_or_explicit_save() {
    let dir = TempDirectory::new();
    let root = dir.0.join("invalid-recovery");
    fs::write(&root, b"not a directory").expect("fixture");
    let mut desktop = SheetDesktopService::with_recovery_root(root.clone());
    let doc = desktop.create_document();
    let changed = desktop
        .set_boolean(&doc.id, &doc.worksheets[0].id, "A1", true)
        .expect("edit");
    assert!(
        desktop
            .autosave_document(&changed.id, changed.revision)
            .is_err()
    );
    assert_eq!(
        desktop.get_document(&changed.id).expect("document"),
        changed
    );
    let path = dir.0.join("normal.tko");
    desktop
        .save_document(&changed.id, changed.revision, text(&path))
        .expect("explicit save");
    assert!(path.is_file());
    assert_eq!(fs::read(&root).expect("unchanged"), b"not a directory");
}

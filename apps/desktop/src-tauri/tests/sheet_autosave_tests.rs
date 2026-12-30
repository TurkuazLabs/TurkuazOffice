// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/tests/sheet_autosave_tests.rs
// Amac: Sheet autosave snapshot publication ve session isolation
// Modul - Test Rust
// Version: 0.1.2
// Aciklama: Gercek temp disk, dirty revision, no-op ve crash retention
// Bagimli Oldugu Katman: Service -> Tool

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use turkuaz_office_desktop_lib::config::constants::MAX_SHEET_RECOVERY_SCAN_ENTRIES;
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
    let metadata =
        RecoveryMetadataTool::deserialize(&fs::read(&sidecar).expect("sidecar")).expect("metadata");
    assert_eq!(restored.id.as_str(), edited.id);
    assert_eq!(restored.revision, edited.revision);
    assert_eq!(metadata.document_id, edited.id);
    assert_eq!(metadata.source_path.as_deref(), Some(saved.path.as_str()));
    assert_eq!(metadata.persisted_revision, created.revision);
    assert_eq!(metadata.recovery_revision, edited.revision);
    assert_eq!(
        metadata.package_sha256.as_deref(),
        Some(RecoveryMetadataTool::package_sha256(&bytes).as_str())
    );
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
fn live_sessions_with_same_document_id_preserve_foreign_snapshots() {
    let dir = TempDirectory::new();
    let root = dir.0.join("recovery");
    let first_path = dir.0.join("first.tko");
    let second_path = dir.0.join("second.tko");
    let mut first = SheetDesktopService::with_recovery_root(root.clone());
    let created = first.create_document();
    let first_edit = first
        .set_text(
            &created.id,
            &created.worksheets[0].id,
            "A1",
            "First live session",
        )
        .expect("first edit");
    let first_snapshot = first
        .autosave_document(&first_edit.id, first_edit.revision)
        .expect("first tick")
        .expect("first snapshot");
    let first_package = root.join(format!("snapshot-{}.tko", first_snapshot.snapshot_id));
    let first_metadata = root.join(format!("snapshot-{}.yml", first_snapshot.snapshot_id));
    let first_bytes = fs::read(&first_package).expect("first package");
    let first_sidecar = fs::read(&first_metadata).expect("first metadata");

    let mut second = SheetDesktopService::with_recovery_root(root.clone());
    let scan = second.scan_recovery().expect("scan foreign snapshot");
    assert_eq!(scan.invalid_entries, 0);
    assert_eq!(scan.candidates.len(), 1);
    assert_eq!(scan.candidates[0].snapshot_id, first_snapshot.snapshot_id);
    let restored = second
        .restore_recovery(&first_snapshot.snapshot_id, first_edit.revision)
        .expect("restore detached copy");
    assert_eq!(restored, first_edit);
    let second_edit = second
        .set_text(
            &restored.id,
            &restored.worksheets[0].id,
            "A1",
            "Second live session",
        )
        .expect("second edit");
    let second_snapshot = second
        .autosave_document(&second_edit.id, second_edit.revision)
        .expect("second tick")
        .expect("second snapshot");
    assert_ne!(first_snapshot.snapshot_id, second_snapshot.snapshot_id);
    let second_package = root.join(format!("snapshot-{}.tko", second_snapshot.snapshot_id));
    let second_metadata = root.join(format!("snapshot-{}.yml", second_snapshot.snapshot_id));
    let second_bytes = fs::read(&second_package).expect("second package");
    let second_sidecar = fs::read(&second_metadata).expect("second metadata");
    assert_eq!(count(&root), 4);

    assert_eq!(
        fs::read(&first_package).expect("foreign package unchanged"),
        first_bytes
    );
    assert_eq!(
        fs::read(&first_metadata).expect("foreign metadata unchanged"),
        first_sidecar
    );
    assert_eq!(
        first.get_document(&first_edit.id).expect("first document"),
        first_edit
    );
    let first_save = first
        .save_document(&first_edit.id, first_edit.revision, text(&first_path))
        .expect("save first");
    assert!(first_save.recovery_cleared);
    assert!(!first_package.exists());
    assert!(!first_metadata.exists());
    assert_eq!(count(&root), 2);
    assert_eq!(
        fs::read(&second_package).expect("foreign package unchanged"),
        second_bytes
    );
    assert_eq!(
        fs::read(&second_metadata).expect("foreign metadata unchanged"),
        second_sidecar
    );
    assert_eq!(
        second
            .get_document(&second_edit.id)
            .expect("second document"),
        second_edit
    );

    let saved_first = fs::read(&first_path).expect("first saved file");
    let second_save = second
        .save_document_as(&second_edit.id, second_edit.revision, text(&second_path))
        .expect("save second independently");
    assert!(second_save.recovery_cleared);
    assert_eq!(count(&root), 0);
    assert_eq!(
        fs::read(&first_path).expect("first file unchanged"),
        saved_first
    );
    let saved_second = fs::read(&second_path).expect("second saved file");
    assert_ne!(saved_first, saved_second);

    first
        .close_document(&first_edit.id, first_edit.revision, false)
        .expect("close first");
    second
        .close_document(&second_edit.id, second_edit.revision, false)
        .expect("close second");
    let (first_reopened, _) = first
        .open_document(text(&first_path))
        .expect("reopen first");
    let (second_reopened, _) = second
        .open_document(text(&second_path))
        .expect("reopen second");
    assert_eq!(first_reopened, first_edit);
    assert_eq!(second_reopened, second_edit);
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

#[test]
fn crash_snapshot_restores_without_attaching_or_overwriting_original() {
    let dir = TempDirectory::new();
    let root = dir.0.join("recovery");
    let source = dir.0.join("source.tko");
    let recovered = dir.0.join("recovered.tko");
    let mut first = SheetDesktopService::with_recovery_root(root.clone());
    let created = first.create_document();
    first
        .save_document(&created.id, created.revision, text(&source))
        .expect("save");
    let original = fs::read(&source).expect("original");
    let edited = first
        .set_text(&created.id, &created.worksheets[0].id, "A1", "Recover me")
        .expect("edit");
    let receipt = first
        .autosave_document(&edited.id, edited.revision)
        .expect("tick")
        .expect("snapshot");
    assert!(
        first
            .scan_recovery()
            .expect("scan own")
            .candidates
            .is_empty()
    );
    drop(first);

    let mut desktop = SheetDesktopService::with_recovery_root(root.clone());
    let scan = desktop.scan_recovery().expect("scan");
    assert_eq!(scan.invalid_entries, 0);
    assert_eq!(scan.candidates.len(), 1);
    assert_eq!(scan.candidates[0].snapshot_id, receipt.snapshot_id);
    assert_eq!(scan.candidates[0].recovery_revision, edited.revision);
    assert_eq!(
        desktop.restore_recovery(&receipt.snapshot_id, created.revision),
        Err(SheetRecoveryError::RevisionConflict)
    );
    let view = desktop
        .restore_recovery(&receipt.snapshot_id, edited.revision)
        .expect("restore");
    assert_eq!(view, edited);
    assert!(
        desktop
            .restore_recovery(&receipt.snapshot_id, edited.revision)
            .is_err()
    );
    assert!(
        desktop
            .save_document(&view.id, view.revision, text(&source))
            .is_err()
    );
    desktop
        .save_document_as(&view.id, view.revision, text(&recovered))
        .expect("save recovery separately");
    assert_eq!(fs::read(&source).expect("source unchanged"), original);
    assert!(recovered.is_file());
    assert_eq!(count(&root), 2);
}

#[test]
fn recovery_scan_validates_pair_and_marks_old_snapshot_without_deleting() {
    let dir = TempDirectory::new();
    let root = dir.0.join("recovery");
    let mut first = SheetDesktopService::with_recovery_root(root.clone());
    let doc = first.create_document();
    let edited = first
        .set_boolean(&doc.id, &doc.worksheets[0].id, "A1", true)
        .expect("edit");
    let receipt = first
        .autosave_document(&edited.id, edited.revision)
        .expect("tick")
        .expect("snapshot");
    drop(first);
    let package = root.join(format!("snapshot-{}.tko", receipt.snapshot_id));
    let sidecar = root.join(format!("snapshot-{}.yml", receipt.snapshot_id));
    let mut metadata =
        RecoveryMetadataTool::deserialize(&fs::read(&sidecar).expect("sidecar")).expect("metadata");
    metadata.created_at_unix_ms = 1;
    fs::write(
        &sidecar,
        RecoveryMetadataTool::serialize(&metadata).expect("serialize"),
    )
    .expect("old metadata");
    fs::write(root.join("snapshot-123.yml"), b"invalid").expect("bad metadata");
    let mut desktop = SheetDesktopService::with_recovery_root(root.clone());
    let scan = desktop.scan_recovery().expect("scan");
    assert_eq!(scan.invalid_entries, 1);
    assert_eq!(scan.candidates.len(), 1);
    assert!(scan.candidates[0].past_retention_age);
    assert_eq!(count(&root), 3);
    assert_eq!(
        desktop.restore_recovery("../outside", edited.revision),
        Err(SheetRecoveryError::InvalidSnapshotId)
    );

    metadata.document_id = "wrong-document".to_owned();
    fs::write(
        &sidecar,
        RecoveryMetadataTool::serialize(&metadata).expect("serialize"),
    )
    .expect("mismatched metadata");
    let scan = desktop.scan_recovery().expect("scan mismatch");
    assert_eq!(scan.invalid_entries, 2);
    assert!(scan.candidates.is_empty());
    assert_eq!(
        desktop.restore_recovery(&receipt.snapshot_id, edited.revision),
        Err(SheetRecoveryError::MetadataInvalid)
    );
    assert!(package.is_file());
    assert!(sidecar.is_file());
}

#[test]
fn recovery_inventory_limit_is_explicit_and_non_destructive() {
    let dir = TempDirectory::new();
    let root = dir.0.join("recovery");
    fs::create_dir(&root).expect("directory");
    for index in 0..=MAX_SHEET_RECOVERY_SCAN_ENTRIES {
        fs::write(root.join(format!("entry-{index}")), b"").expect("fixture");
    }
    let desktop = SheetDesktopService::with_recovery_root(root.clone());
    assert_eq!(
        desktop.scan_recovery(),
        Err(SheetRecoveryError::ScanLimitExceeded)
    );
    assert_eq!(count(&root), MAX_SHEET_RECOVERY_SCAN_ENTRIES + 1);
}

#[test]
fn versioned_recovery_rejects_modified_package_and_missing_digest() {
    let dir = TempDirectory::new();
    let root = dir.0.join("recovery");
    let mut first = SheetDesktopService::with_recovery_root(root.clone());
    let doc = first.create_document();
    let edited = first
        .set_text(&doc.id, &doc.worksheets[0].id, "A1", "Recovery integrity")
        .expect("edit");
    let receipt = first
        .autosave_document(&edited.id, edited.revision)
        .expect("tick")
        .expect("snapshot");
    drop(first);

    let package = root.join(format!("snapshot-{}.tko", receipt.snapshot_id));
    let sidecar = root.join(format!("snapshot-{}.yml", receipt.snapshot_id));
    let original = fs::read(&package).expect("package");
    let original_sidecar = fs::read(&sidecar).expect("sidecar");
    let mut desktop = SheetDesktopService::with_recovery_root(root.clone());
    assert_eq!(desktop.scan_recovery().expect("valid").candidates.len(), 1);

    let mut changed = original.clone();
    changed.push(0);
    fs::write(&package, &changed).expect("changed package");
    let scan = desktop.scan_recovery().expect("scan changed");
    assert_eq!(scan.invalid_entries, 1);
    assert!(scan.candidates.is_empty());
    assert_eq!(
        desktop.restore_recovery(&receipt.snapshot_id, edited.revision),
        Err(SheetRecoveryError::MetadataInvalid)
    );
    assert_eq!(
        fs::read(&package).expect("unchanged invalid package"),
        changed
    );

    fs::write(&package, &original).expect("restore package");
    let mut metadata = RecoveryMetadataTool::deserialize(&original_sidecar).expect("metadata");
    metadata.package_sha256 = None;
    fs::write(
        &sidecar,
        RecoveryMetadataTool::serialize(&metadata).expect("serialize"),
    )
    .expect("remove digest");
    let scan = desktop.scan_recovery().expect("scan missing digest");
    assert_eq!(scan.invalid_entries, 1);
    assert!(scan.candidates.is_empty());
    assert_eq!(
        desktop.restore_recovery(&receipt.snapshot_id, edited.revision),
        Err(SheetRecoveryError::MetadataInvalid)
    );
    assert_eq!(count(&root), 2);

    fs::write(&sidecar, original_sidecar).expect("restore metadata");
    assert_eq!(
        desktop
            .restore_recovery(&receipt.snapshot_id, edited.revision)
            .expect("restore verified package"),
        edited
    );
}

#[test]
fn legacy_sheet_snapshot_without_digest_remains_recoverable() {
    let dir = TempDirectory::new();
    let root = dir.0.join("recovery");
    let mut first = SheetDesktopService::with_recovery_root(root.clone());
    let doc = first.create_document();
    let edited = first
        .set_text(&doc.id, &doc.worksheets[0].id, "A1", "Legacy recovery")
        .expect("edit");
    let receipt = first
        .autosave_document(&edited.id, edited.revision)
        .expect("tick")
        .expect("snapshot");
    drop(first);

    let (legacy_id, _) = receipt.snapshot_id.rsplit_once('-').expect("version");
    let package = root.join(format!("snapshot-{}.tko", receipt.snapshot_id));
    let sidecar = root.join(format!("snapshot-{}.yml", receipt.snapshot_id));
    let mut metadata =
        RecoveryMetadataTool::deserialize(&fs::read(&sidecar).expect("sidecar")).expect("metadata");
    metadata.snapshot_id = legacy_id.to_owned();
    metadata.package_sha256 = None;
    fs::rename(&package, root.join(format!("snapshot-{legacy_id}.tko"))).expect("legacy package");
    fs::write(
        root.join(format!("snapshot-{legacy_id}.yml")),
        RecoveryMetadataTool::serialize(&metadata).expect("serialize"),
    )
    .expect("legacy metadata");
    fs::remove_file(sidecar).expect("remove versioned metadata");

    let mut desktop = SheetDesktopService::with_recovery_root(root.clone());
    let scan = desktop.scan_recovery().expect("legacy scan");
    assert_eq!(scan.invalid_entries, 0);
    assert_eq!(scan.candidates.len(), 1);
    assert_eq!(
        desktop
            .restore_recovery(legacy_id, edited.revision)
            .expect("legacy restore"),
        edited
    );
    assert_eq!(count(&root), 2);
}

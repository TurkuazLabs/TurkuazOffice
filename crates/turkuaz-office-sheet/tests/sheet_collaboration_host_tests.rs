// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/tests/sheet_collaboration_host_tests.rs
// Amac: Baglanti, belge ACL ve ortak hucre otoritesi izolasyon testleri
// Modul - FileType: Test - Rust
// Version: 0.13.4
// Aciklama: Gercek journal uzerinde revoke, restart ve farkli belge kapsam testi
// Bagimli Oldugu Katman: Service -> Repository

#![cfg(not(target_arch = "wasm32"))]

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use turkuaz_office_sheet::repositories::sheet_collaboration_journal::JournalError;
use turkuaz_office_sheet::services::sheet_collaboration_host_service::{
    HostCollaborationError as Error, SheetCollaborationHostService as Host,
};
use turkuaz_office_sheet::services::sheet_collaboration_service::SheetCollaborationError;
use turkuaz_office_sheet::services::sheet_durable_collaboration_service::{
    DocumentAccess, DurableCollaborationError,
};
use turkuaz_office_sheet::{
    CellAddress, CellValue, InMemorySheetDocumentRepository, SequentialSheetIdTool, SheetService,
    SheetTkoPackageService, WorksheetId,
};

const SHARED: &str = "0123456789abcdef0123456789abcdef";
const OTHER: &str = "1123456789abcdef0123456789abcdef";
const UNKNOWN: &str = "2123456789abcdef0123456789abcdef";
const OP: &str = "3123456789abcdef0123456789abcdef";
const LATER_OP: &str = "4123456789abcdef0123456789abcdef";
const A1: CellAddress = CellAddress { row: 0, column: 0 };
const B1: CellAddress = CellAddress { row: 0, column: 1 };

struct Journal {
    path: PathBuf,
}

impl Journal {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "turkuaz-collab-host-{}-{}.journal",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        Self { path }
    }

    fn file(&self) -> File {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.path)
            .unwrap()
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn workbook() -> (Vec<u8>, WorksheetId) {
    let mut sheet = SheetService::new(
        InMemorySheetDocumentRepository::new(),
        SequentialSheetIdTool::new(),
    );
    let document = sheet.create_document("Shared");
    (
        SheetTkoPackageService::serialize(&document, env!("CARGO_PKG_VERSION")).unwrap(),
        document.worksheets[0].id.clone(),
    )
}

fn set_writer(host: &mut Host, shared_id: &str, principal: &str) {
    host.set_access(shared_id, principal, Some(DocumentAccess::Write))
        .unwrap();
}

fn changes() -> BTreeMap<CellAddress, Option<CellValue>> {
    BTreeMap::from([(A1, Some(CellValue::Text("saved".to_owned())))])
}

#[test]
fn deny_by_default_read_only_and_first_editor_rule() {
    let journal = Journal::new();
    let (bytes, ws) = workbook();
    let mut host = Host::new();
    host.initialize_document(SHARED, journal.file(), &bytes)
        .unwrap();
    let alice = host.attach_authenticated("alice").unwrap();
    let bob = host.attach_authenticated("bob").unwrap();
    let reader = host.attach_authenticated("reader").unwrap();
    assert_eq!(host.open_document(alice, SHARED), Err(Error::Unauthorized));
    assert_eq!(host.open_document(alice, UNKNOWN), Err(Error::Unauthorized));
    set_writer(&mut host, SHARED, "alice");
    set_writer(&mut host, SHARED, "bob");
    host.set_access(SHARED, "reader", Some(DocumentAccess::Read))
        .unwrap();
    assert_eq!(host.snapshot(alice, SHARED), Err(Error::NotOpen));
    host.open_document(alice, SHARED).unwrap();
    host.open_document(bob, SHARED).unwrap();
    host.open_document(reader, SHARED).unwrap();
    assert_eq!(
        host.begin_edit(reader, SHARED, &ws, &[A1], 0),
        Err(Error::Unauthorized)
    );
    let a = host.begin_edit(alice, SHARED, &ws, &[A1], 0).unwrap();
    assert_eq!(
        host.begin_edit(bob, SHARED, &ws, &[A1], 0),
        Err(Error::Durable(DurableCollaborationError::Lease(
            SheetCollaborationError::CellLocked
        )))
    );
    let b = host.begin_edit(bob, SHARED, &ws, &[B1], 0).unwrap();
    assert_eq!(
        host.lock_owner(reader, SHARED, &ws, A1).unwrap(),
        Some("alice".to_owned())
    );
    assert_eq!(
        host.commit(reader, SHARED, Some(a.id), OP, &ws, changes()),
        Err(Error::Unauthorized)
    );
    assert_eq!(
        host.commit(alice, SHARED, Some(a.id), OP, &ws, changes())
            .unwrap()
            .revision,
        1
    );
    assert_eq!(host.lock_owner(reader, SHARED, &ws, A1).unwrap(), None);
    assert_eq!(
        host.lock_owner(reader, SHARED, &ws, B1).unwrap(),
        Some("bob".to_owned())
    );
    host.cancel(bob, SHARED, b.id).unwrap();
    assert_eq!(host.snapshot(reader, SHARED).unwrap().revision, 1);
}

#[test]
fn acl_change_fences_all_principal_connections_only_on_changed_document() {
    let first = Journal::new();
    let second = Journal::new();
    let duplicate = Journal::new();
    let (bytes, ws) = workbook();
    let mut host = Host::new();
    host.initialize_document(SHARED, first.file(), &bytes)
        .unwrap();
    host.initialize_document(OTHER, second.file(), &bytes)
        .unwrap();
    assert_eq!(
        host.initialize_document(SHARED, duplicate.file(), &bytes),
        Err(Error::DuplicateDocument)
    );
    assert_eq!(fs::metadata(&duplicate.path).unwrap().len(), 0);
    set_writer(&mut host, SHARED, "alice");
    set_writer(&mut host, OTHER, "alice");
    set_writer(&mut host, SHARED, "bob");
    let a = host.attach_authenticated("alice").unwrap();
    let a2 = host.attach_authenticated("alice").unwrap();
    let b = host.attach_authenticated("bob").unwrap();
    host.open_document(a, SHARED).unwrap();
    host.open_document(a2, SHARED).unwrap();
    host.open_document(a, OTHER).unwrap();
    host.open_document(b, SHARED).unwrap();
    assert_eq!(host.open_document(b, OTHER), Err(Error::Unauthorized));
    let old = host.begin_edit(a, SHARED, &ws, &[A1], 0).unwrap();
    host.begin_edit(a2, SHARED, &ws, &[B1], 0).unwrap();
    let independent = host.begin_edit(a, OTHER, &ws, &[A1], 0).unwrap();
    assert_eq!(
        host.renew(a, SHARED, independent.id),
        Err(Error::Durable(DurableCollaborationError::Lease(
            SheetCollaborationError::LeaseNotOwned
        )))
    );
    host.set_access(SHARED, "alice", Some(DocumentAccess::Read))
        .unwrap();
    assert_eq!(host.snapshot(a, SHARED), Err(Error::NotOpen));
    assert_eq!(host.snapshot(a2, SHARED), Err(Error::NotOpen));
    assert_eq!(
        host.commit(a, SHARED, Some(old.id), OP, &ws, changes()),
        Err(Error::Unauthorized)
    );
    let b_lease = host.begin_edit(b, SHARED, &ws, &[A1, B1], 0).unwrap();
    host.open_document(a, SHARED).unwrap();
    assert_eq!(host.snapshot(a, SHARED).unwrap().revision, 0);
    assert_eq!(
        host.lock_owner(a, OTHER, &ws, A1).unwrap(),
        Some("alice".to_owned())
    );
    host.renew(a, OTHER, independent.id).unwrap();
    host.set_access(SHARED, "alice", None).unwrap();
    assert_eq!(host.snapshot(a, SHARED), Err(Error::Unauthorized));
    host.disconnect(a);
    assert_eq!(host.snapshot(a, OTHER), Err(Error::Unauthorized));
    let fresh = host.attach_authenticated("alice").unwrap();
    host.open_document(fresh, OTHER).unwrap();
    assert_eq!(host.lock_owner(fresh, OTHER, &ws, A1).unwrap(), None);
    host.cancel(b, SHARED, b_lease.id).unwrap();
}

#[test]
fn recovery_requires_fresh_connection_and_explicit_acl_before_retry() {
    let journal = Journal::new();
    let (bytes, ws) = workbook();
    let mut host = Host::new();
    host.initialize_document(SHARED, journal.file(), &bytes)
        .unwrap();
    set_writer(&mut host, SHARED, "alice");
    let a = host.attach_authenticated("alice").unwrap();
    host.open_document(a, SHARED).unwrap();
    let lease = host.begin_edit(a, SHARED, &ws, &[A1], 0).unwrap();
    let receipt = host
        .commit(a, SHARED, Some(lease.id), OP, &ws, changes())
        .unwrap();
    let expected = host.snapshot(a, SHARED).unwrap();
    host.set_access(SHARED, "alice", None).unwrap();
    assert_eq!(
        host.commit(a, SHARED, None, OP, &ws, changes()),
        Err(Error::Unauthorized)
    );
    drop(host);
    let mut host = Host::new();
    host.recover_document(SHARED, journal.file()).unwrap();
    assert_eq!(host.open_document(a, SHARED), Err(Error::Unauthorized));
    let fresh = host.attach_authenticated("alice").unwrap();
    assert_ne!(a, fresh);
    assert_eq!(host.open_document(fresh, SHARED), Err(Error::Unauthorized));
    set_writer(&mut host, SHARED, "alice");
    host.open_document(fresh, SHARED).unwrap();
    let replay = host
        .commit(fresh, SHARED, None, OP, &ws, changes())
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(receipt.sequence, replay.sequence);
    assert_eq!(receipt.revision, replay.revision);
    assert_eq!(host.snapshot(fresh, SHARED).unwrap(), expected);
    host.close_document(fresh, SHARED);
    assert_eq!(host.snapshot(fresh, SHARED), Err(Error::NotOpen));
}

#[test]
fn backup_restores_committed_prefix_and_receipts_without_copying_active_locks() {
    let journal = Journal::new();
    let backup = Journal::new();
    let (bytes, ws) = workbook();
    let mut host = Host::new();
    host.initialize_document(SHARED, journal.file(), &bytes)
        .unwrap();
    set_writer(&mut host, SHARED, "alice");
    let user = host.attach_authenticated("alice").unwrap();
    host.open_document(user, SHARED).unwrap();
    let lease = host.begin_edit(user, SHARED, &ws, &[A1], 0).unwrap();
    host.commit(user, SHARED, Some(lease.id), OP, &ws, changes())
        .unwrap();
    let expected = host.snapshot(user, SHARED).unwrap();
    let later = host.begin_edit(user, SHARED, &ws, &[B1], 1).unwrap();
    let receipt = host.backup_document(SHARED, backup.file()).unwrap();
    let saved_bytes = fs::read(&backup.path).unwrap();
    assert_eq!(receipt.bytes, fs::metadata(&journal.path).unwrap().len());
    assert_eq!(receipt.bytes, saved_bytes.len() as u64);
    assert_eq!(receipt.sequence, 1);
    assert_eq!(
        host.backup_document(SHARED, backup.file()),
        Err(Error::Durable(DurableCollaborationError::Journal(
            JournalError::BackupTargetNotEmpty
        )))
    );
    assert_eq!(
        host.backup_document(SHARED, journal.file()),
        Err(Error::Durable(DurableCollaborationError::Journal(
            JournalError::BackupTargetNotEmpty
        )))
    );
    assert_eq!(fs::read(&backup.path).unwrap(), saved_bytes);
    assert_eq!(fs::metadata(&journal.path).unwrap().len(), receipt.bytes);
    host.commit(
        user,
        SHARED,
        Some(later.id),
        LATER_OP,
        &ws,
        BTreeMap::from([(B1, Some(CellValue::Text("later".to_owned())))]),
    )
    .unwrap();
    assert_eq!(host.snapshot(user, SHARED).unwrap().revision, 2);
    assert_eq!(fs::read(&backup.path).unwrap(), saved_bytes);
    drop(host);

    let source_bytes = fs::read(&journal.path).unwrap();
    assert!(source_bytes.starts_with(&saved_bytes));
    assert!(source_bytes.len() > saved_bytes.len());
    // Restore is offline: the former authority must be stopped first.
    let mut restored = Host::new();
    restored.recover_document(SHARED, backup.file()).unwrap();
    let fresh = restored.attach_authenticated("alice").unwrap();
    assert_eq!(
        restored.open_document(fresh, SHARED),
        Err(Error::Unauthorized)
    );
    set_writer(&mut restored, SHARED, "alice");
    restored.open_document(fresh, SHARED).unwrap();
    assert_eq!(restored.snapshot(fresh, SHARED).unwrap(), expected);
    assert_eq!(restored.lock_owner(fresh, SHARED, &ws, B1).unwrap(), None);
    let replay = restored
        .commit(fresh, SHARED, None, OP, &ws, changes())
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.sequence, 1);
    assert_eq!(restored.snapshot(fresh, SHARED).unwrap().revision, 1);
}

#[test]
fn failed_backup_does_not_poison_live_document_or_mutate_source() {
    let journal = Journal::new();
    let target = Journal::new();
    let (bytes, ws) = workbook();
    let mut host = Host::new();
    host.initialize_document(SHARED, journal.file(), &bytes)
        .unwrap();
    let before = fs::metadata(&journal.path).unwrap().len();
    let read_only = File::open(&target.path).unwrap();
    assert!(host.backup_document(SHARED, read_only).is_err());
    assert_eq!(fs::metadata(&journal.path).unwrap().len(), before);
    set_writer(&mut host, SHARED, "alice");
    let user = host.attach_authenticated("alice").unwrap();
    host.open_document(user, SHARED).unwrap();
    let lease = host.begin_edit(user, SHARED, &ws, &[A1], 0).unwrap();
    host.commit(user, SHARED, Some(lease.id), OP, &ws, changes())
        .unwrap();
    assert_eq!(host.snapshot(user, SHARED).unwrap().revision, 1);
}

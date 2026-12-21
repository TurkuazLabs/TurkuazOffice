// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/tests/sheet_durable_collaboration_tests.rs
// Amac: Kalici ortak hucre islemleri, tekrar ve restart izolasyonu
// Modul - FileType: Test - Rust
// Version: 0.13.4
// Aciklama: Gercek dosya, kayip ACK, ACL siniri, bozuk kuyruk ve no-op testleri
// Bagimli Oldugu Katman: Service -> Repository

#![cfg(not(target_arch = "wasm32"))]

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use turkuaz_office_sheet::repositories::sheet_collaboration_journal::JournalError;
use turkuaz_office_sheet::services::sheet_durable_collaboration_service::{
    DocumentAccess, DurableCollaborationError as Error, DurableSheetCollaborationService as Server,
};
use turkuaz_office_sheet::{
    CellAddress, CellValue, InMemorySheetDocumentRepository, SequentialSheetIdTool, SheetService,
    SheetTkoPackageService, WorksheetId,
};

const SHARED: &str = "0123456789abcdef0123456789abcdef";
const OTHER: &str = "1123456789abcdef0123456789abcdef";
const OP1: &str = "2123456789abcdef0123456789abcdef";
const OP2: &str = "3123456789abcdef0123456789abcdef";
const A1: CellAddress = CellAddress { row: 0, column: 0 };
const B1: CellAddress = CellAddress { row: 0, column: 1 };

struct Fixture {
    path: PathBuf,
    bytes: Vec<u8>,
    worksheet: WorksheetId,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "turkuaz-collab-{}-{}.journal",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let file = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        drop(file);
        let mut sheet = SheetService::new(
            InMemorySheetDocumentRepository::new(),
            SequentialSheetIdTool::new(),
        );
        let doc = sheet.create_document("Shared");
        Self {
            path,
            bytes: SheetTkoPackageService::serialize(&doc, env!("CARGO_PKG_VERSION")).unwrap(),
            worksheet: doc.worksheets[0].id.clone(),
        }
    }

    fn file(&self) -> File {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.path)
            .unwrap()
    }

    fn initialize(&self) -> Server {
        Server::initialize(self.file(), SHARED, &self.bytes).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn text(value: &str) -> Option<CellValue> {
    Some(CellValue::Text(value.to_owned()))
}

#[test]
fn acknowledged_edits_survive_restart_and_lost_ack_retries_do_not_reapply() {
    let fixture = Fixture::new();
    let ws = &fixture.worksheet;
    let mut server = fixture.initialize();
    let alice = server.connect("alice", DocumentAccess::Write).unwrap();
    let bob = server.connect("bob", DocumentAccess::Write).unwrap();
    let a = server.begin_edit(alice, ws, &[A1], 0, 0).unwrap();
    let b = server.begin_edit(bob, ws, &[B1], 0, 0).unwrap();
    let first = server
        .commit(
            alice,
            Some(a.id),
            OP1,
            ws,
            BTreeMap::from([(A1, text("first"))]),
            1,
        )
        .unwrap();
    let second = server
        .commit(
            bob,
            Some(b.id),
            OP2,
            ws,
            BTreeMap::from([(B1, text("second"))]),
            2,
        )
        .unwrap();
    assert_eq!((first.sequence, first.revision), (1, 1));
    assert_eq!((second.sequence, second.revision), (2, 2));
    let before = server.snapshot(alice).unwrap();
    drop(server);

    let mut recovered = Server::recover(fixture.file(), SHARED).unwrap();
    assert_eq!(recovered.shared_id(), SHARED);
    assert_eq!(recovered.snapshot(alice), Err(Error::Unauthorized));
    let fresh = recovered.connect("alice", DocumentAccess::Write).unwrap();
    assert_eq!(recovered.snapshot(fresh).unwrap(), before);
    assert_eq!(recovered.lock_owner(fresh, ws, A1, 0).unwrap(), None);
    let receipt = recovered
        .commit(
            fresh,
            None,
            OP1,
            ws,
            BTreeMap::from([(A1, text("first"))]),
            0,
        )
        .unwrap();
    assert_eq!(
        (receipt.sequence, receipt.revision, receipt.replayed),
        (1, 1, true)
    );
    assert_eq!(recovered.snapshot(fresh).unwrap(), before);
    assert_eq!(
        recovered.commit(
            fresh,
            None,
            OP1,
            ws,
            BTreeMap::from([(A1, text("other"))]),
            0
        ),
        Err(Error::OperationConflict)
    );
    let stranger = recovered
        .connect("stranger", DocumentAccess::Write)
        .unwrap();
    assert_eq!(
        recovered.commit(
            stranger,
            None,
            OP1,
            ws,
            BTreeMap::from([(A1, text("first"))]),
            0
        ),
        Err(Error::OperationConflict)
    );
}

#[test]
fn no_op_has_a_durable_receipt_without_revision_increment() {
    let fixture = Fixture::new();
    let ws = &fixture.worksheet;
    let mut server = fixture.initialize();
    let user = server.connect("user", DocumentAccess::Write).unwrap();
    let lease = server.begin_edit(user, ws, &[A1], 0, 0).unwrap();
    let receipt = server
        .commit(
            user,
            Some(lease.id),
            OP1,
            ws,
            BTreeMap::from([(A1, None)]),
            0,
        )
        .unwrap();
    assert_eq!((receipt.sequence, receipt.revision), (1, 0));
    drop(server);
    let mut server = Server::recover(fixture.file(), SHARED).unwrap();
    let user = server.connect("user", DocumentAccess::Write).unwrap();
    let replay = server
        .commit(user, None, OP1, ws, BTreeMap::from([(A1, None)]), 0)
        .unwrap();
    assert_eq!(
        (replay.sequence, replay.revision, replay.replayed),
        (1, 0, true)
    );
    let next = server.begin_edit(user, ws, &[A1], 0, 0).unwrap();
    let receipt = server
        .commit(
            user,
            Some(next.id),
            OP2,
            ws,
            BTreeMap::from([(A1, text("yes"))]),
            0,
        )
        .unwrap();
    assert_eq!((receipt.sequence, receipt.revision), (2, 1));
}

#[test]
fn read_only_revoked_and_wrong_lease_requests_do_not_write() {
    let fixture = Fixture::new();
    let ws = &fixture.worksheet;
    let mut server = fixture.initialize();
    let reader = server.connect("reader", DocumentAccess::Read).unwrap();
    let writer = server.connect("writer", DocumentAccess::Write).unwrap();
    let lease = server.begin_edit(writer, ws, &[A1], 0, 0).unwrap();
    assert_eq!(
        server.begin_edit(reader, ws, &[B1], 0, 0),
        Err(Error::Unauthorized)
    );
    assert_eq!(
        server.commit(
            reader,
            Some(lease.id),
            OP1,
            ws,
            BTreeMap::from([(A1, text("bad"))]),
            0
        ),
        Err(Error::Unauthorized)
    );
    let before = fs::metadata(&fixture.path).unwrap().len();
    assert_eq!(
        server.commit(
            writer,
            None,
            OP1,
            ws,
            BTreeMap::from([(A1, text("bad"))]),
            0
        ),
        Err(Error::MissingLease)
    );
    server.disconnect(writer);
    assert_eq!(
        server.commit(
            writer,
            Some(lease.id),
            OP1,
            ws,
            BTreeMap::from([(A1, text("bad"))]),
            0
        ),
        Err(Error::Unauthorized)
    );
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), before);
    assert_eq!(server.snapshot(reader).unwrap().revision, 0);
}

#[test]
fn second_authority_and_wrong_shared_identity_are_rejected_without_truncation() {
    let fixture = Fixture::new();
    let server = fixture.initialize();
    assert!(matches!(
        Server::recover(fixture.file(), SHARED),
        Err(Error::Journal(JournalError::LockUnavailable))
    ));
    drop(server);
    let before = fs::read(&fixture.path).unwrap();
    assert!(matches!(
        Server::recover(fixture.file(), OTHER),
        Err(Error::WrongDocument)
    ));
    assert!(matches!(
        Server::initialize(fixture.file(), SHARED, &fixture.bytes),
        Err(Error::InvalidJournal)
    ));
    assert_eq!(fs::read(&fixture.path).unwrap(), before);
}

#[test]
fn torn_tail_fails_closed_without_modifying_acknowledged_records() {
    let fixture = Fixture::new();
    let server = fixture.initialize();
    drop(server);
    let mut file = OpenOptions::new().append(true).open(&fixture.path).unwrap();
    file.write_all(&[1, 2, 3]).unwrap();
    file.sync_all().unwrap();
    drop(file);
    let before = fs::read(&fixture.path).unwrap();
    assert!(matches!(
        Server::recover(fixture.file(), SHARED),
        Err(Error::Journal(JournalError::Corrupt))
    ));
    assert_eq!(fs::read(&fixture.path).unwrap(), before);
}

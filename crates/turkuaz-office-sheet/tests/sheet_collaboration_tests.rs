// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/tests/sheet_collaboration_tests.rs
// Amac: Birden fazla Sheet oturumunun hucre yazma izolasyonunu dogrular
// Modul - FileType: Test - Rust
// Version: 0.13.4
// Aciklama: Cakisma, sure asimi, fencing, batch ve veri korunumu testleri
// Bagimli Oldugu Katman: Service -> Repo

use std::collections::BTreeMap;
use std::sync::{Arc, Barrier, Mutex};

use turkuaz_office_sheet::config::constants::{
    MAX_SHEET_COLLAB_BATCH_CELLS, MAX_SHEET_COLLAB_LOCKED_CELLS, MAX_SHEET_COLLAB_SESSIONS,
    MAX_SHEET_ROWS, SHEET_CELL_LEASE_TTL_MS,
};
use turkuaz_office_sheet::services::sheet_collaboration_service::{
    SheetCollaborationError as Error, SheetCollaborationService,
};
use turkuaz_office_sheet::{
    CellAddress, CellValue, InMemorySheetDocumentRepository, SequentialSheetIdTool, SheetError,
};

type Service = SheetCollaborationService<InMemorySheetDocumentRepository, SequentialSheetIdTool>;

const A1: CellAddress = CellAddress { row: 0, column: 0 };
const B1: CellAddress = CellAddress { row: 0, column: 1 };
const C1: CellAddress = CellAddress { row: 0, column: 2 };

fn service() -> Service {
    Service::new(
        InMemorySheetDocumentRepository::new(),
        SequentialSheetIdTool::new(),
    )
}

fn text(value: &str) -> Option<CellValue> {
    Some(CellValue::Text(value.to_owned()))
}

#[test]
fn disjoint_edits_commit_from_same_revision_without_overwriting() {
    let mut server = service();
    let doc = server.create_document("Shared");
    let ws = &doc.worksheets[0].id;
    let alice = server.connect().unwrap();
    let bob = server.connect().unwrap();
    let a = server.begin_edit(alice, &doc.id, ws, &[A1], 0, 0).unwrap();
    assert_eq!(
        server.begin_edit(bob, &doc.id, ws, &[A1], 0, 0),
        Err(Error::CellLocked)
    );
    assert_eq!(server.lock_owner(&doc.id, ws, A1, 0), Ok(Some(alice)));
    let b = server.begin_edit(bob, &doc.id, ws, &[B1], 0, 0).unwrap();
    let first = server
        .commit(bob, b.id, BTreeMap::from([(B1, text("Bob"))]), 1)
        .unwrap();
    assert_eq!(first.revision, 1);
    let merged = server
        .commit(alice, a.id, BTreeMap::from([(A1, text("Alice"))]), 2)
        .unwrap();
    assert_eq!(merged.revision, 2);
    assert_eq!(merged.worksheets[0].cells[&A1], text("Alice").unwrap());
    assert_eq!(merged.worksheets[0].cells[&B1], text("Bob").unwrap());
    assert_eq!(server.lock_owner(&doc.id, ws, A1, 2), Ok(None));
    assert_eq!(
        server.begin_edit(bob, &doc.id, ws, &[A1], 0, 2),
        Err(Error::Sheet(SheetError::RevisionConflict))
    );
}

#[test]
fn simultaneous_requests_for_one_cell_have_exactly_one_winner() {
    let mut server = service();
    let doc = server.create_document("Race");
    let a = server.connect().unwrap();
    let b = server.connect().unwrap();
    let server = Arc::new(Mutex::new(server));
    let barrier = Arc::new(Barrier::new(2));
    let outcomes = std::thread::scope(|scope| {
        let workers: Vec<_> = [a, b]
            .into_iter()
            .map(|session| {
                let server = Arc::clone(&server);
                let barrier = Arc::clone(&barrier);
                let doc = &doc;
                scope.spawn(move || {
                    barrier.wait();
                    server.lock().unwrap().begin_edit(
                        session,
                        &doc.id,
                        &doc.worksheets[0].id,
                        &[A1],
                        doc.revision,
                        0,
                    )
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        outcomes
            .iter()
            .filter(|result| **result == Err(Error::CellLocked))
            .count(),
        1
    );
}

#[test]
fn expiry_fences_old_commit_and_renewal_after_reacquisition() {
    let mut server = service();
    let doc = server.create_document("Expiry");
    let ws = &doc.worksheets[0].id;
    let alice = server.connect().unwrap();
    let bob = server.connect().unwrap();
    let old = server.begin_edit(alice, &doc.id, ws, &[A1], 0, 0).unwrap();
    let deadline = server.renew(alice, old.id, 10).unwrap().expires_at_ms;
    assert_eq!(deadline, SHEET_CELL_LEASE_TTL_MS + 10);
    assert_eq!(
        server.begin_edit(bob, &doc.id, ws, &[A1], 0, deadline - 1),
        Err(Error::CellLocked)
    );
    let fresh = server
        .begin_edit(bob, &doc.id, ws, &[A1], 0, deadline)
        .unwrap();
    assert_ne!(old.id, fresh.id);
    assert_eq!(
        server.commit(alice, old.id, BTreeMap::from([(A1, text("old"))]), deadline),
        Err(Error::LeaseNotOwned)
    );
    assert_eq!(
        server.renew(alice, old.id, deadline),
        Err(Error::LeaseNotOwned)
    );
    assert_eq!(
        server.cancel(alice, fresh.id, deadline),
        Err(Error::LeaseNotOwned)
    );
    let saved = server
        .commit(bob, fresh.id, BTreeMap::from([(A1, text("new"))]), deadline)
        .unwrap();
    assert_eq!(saved.worksheets[0].cells[&A1], text("new").unwrap());
    assert_eq!(server.advance(deadline - 1), Err(Error::ClockRegression));
}

#[test]
fn overlapping_batch_is_rejected_as_a_whole_and_invalid_commit_is_atomic() {
    let mut server = service();
    let doc = server.create_document("Paste");
    let ws = &doc.worksheets[0].id;
    let alice = server.connect().unwrap();
    let bob = server.connect().unwrap();
    let a = server.begin_edit(alice, &doc.id, ws, &[A1], 0, 0).unwrap();
    assert_eq!(
        server.begin_edit(bob, &doc.id, ws, &[A1, B1], 0, 0),
        Err(Error::CellLocked)
    );
    assert_eq!(server.lock_owner(&doc.id, ws, B1, 0), Ok(None));
    server.cancel(alice, a.id, 0).unwrap();
    let b = server
        .begin_edit(bob, &doc.id, ws, &[A1, B1], 0, 0)
        .unwrap();
    assert_eq!(
        server.commit(bob, b.id, BTreeMap::from([(C1, text("injected"))]), 0),
        Err(Error::InvalidBatch)
    );
    assert_eq!(
        server.commit(
            bob,
            b.id,
            BTreeMap::from([(A1, text("valid")), (B1, Some(CellValue::Number(f64::NAN)))]),
            0,
        ),
        Err(Error::Sheet(SheetError::CellNumberNotFinite))
    );
    assert_eq!(server.snapshot(&doc.id), Some(doc.clone()));
    assert_eq!(server.lock_owner(&doc.id, ws, A1, 0), Ok(Some(bob)));
    let committed = server
        .commit(
            bob,
            b.id,
            BTreeMap::from([(A1, text("first")), (B1, text("second"))]),
            1,
        )
        .unwrap();
    assert_eq!(committed.revision, 1);
    assert_eq!(committed.worksheets[0].cells.len(), 2);
    assert_eq!(server.lock_owner(&doc.id, ws, A1, 1), Ok(None));
    assert_eq!(server.lock_owner(&doc.id, ws, B1, 1), Ok(None));
}

#[test]
fn cancel_disconnect_and_document_close_never_change_cell_data() {
    let mut server = service();
    let doc = server.create_document("Cancel");
    let other = server.create_document("Other");
    let ws = &doc.worksheets[0].id;
    let other_ws = &other.worksheets[0].id;
    let alice = server.connect().unwrap();
    let bob = server.connect().unwrap();
    let a = server.begin_edit(alice, &doc.id, ws, &[A1], 0, 0).unwrap();
    let b = server
        .begin_edit(bob, &other.id, other_ws, &[A1], 0, 0)
        .unwrap();
    assert_eq!(server.cancel(bob, a.id, 0), Err(Error::LeaseNotOwned));
    server.disconnect(alice);
    assert_eq!(server.lock_owner(&doc.id, ws, A1, 0), Ok(None));
    assert_eq!(server.renew(alice, a.id, 0), Err(Error::UnknownSession));
    assert_eq!(server.snapshot(&doc.id), Some(doc.clone()));
    server.close_document(&other.id);
    assert_eq!(server.cancel(bob, b.id, 0), Err(Error::LeaseNotOwned));
    let lease = server.begin_edit(bob, &doc.id, ws, &[A1], 0, 0).unwrap();
    server.cancel(bob, lease.id, 0).unwrap();
    assert_eq!(server.snapshot(&doc.id), Some(doc));
}

#[test]
fn no_op_is_revision_neutral_and_lease_ids_are_not_reused() {
    let mut server = service();
    let doc = server.create_document("No-op");
    let ws = &doc.worksheets[0].id;
    let alice = server.connect().unwrap();
    let first = server.begin_edit(alice, &doc.id, ws, &[A1], 0, 0).unwrap();
    assert_eq!(
        server.commit(alice, first.id, BTreeMap::from([(A1, None)]), 0),
        Ok(doc.clone())
    );
    let next = server.begin_edit(alice, &doc.id, ws, &[A1], 0, 0).unwrap();
    assert_ne!(first.id, next.id);
    assert_eq!(server.cancel(alice, first.id, 0), Err(Error::LeaseNotOwned));
    assert_eq!(server.lock_owner(&doc.id, ws, A1, 0), Ok(Some(alice)));
}

#[test]
fn invalid_ranges_and_session_limits_fail_closed() {
    let mut server = service();
    let doc = server.create_document("Bounds");
    let ws = &doc.worksheets[0].id;
    let owner = server.connect().unwrap();
    for addresses in [
        vec![],
        vec![A1, A1],
        vec![A1; MAX_SHEET_COLLAB_BATCH_CELLS + 1],
    ] {
        assert_eq!(
            server.begin_edit(owner, &doc.id, ws, &addresses, 0, 0),
            Err(Error::InvalidBatch)
        );
    }
    let invalid = CellAddress {
        row: MAX_SHEET_ROWS,
        column: 0,
    };
    assert_eq!(
        server.begin_edit(owner, &doc.id, ws, &[invalid], 0, 0),
        Err(Error::Sheet(SheetError::CellOutOfBounds))
    );
    for _ in 1..MAX_SHEET_COLLAB_SESSIONS {
        server.connect().unwrap();
    }
    assert_eq!(server.connect(), Err(Error::SessionLimit));
    server.disconnect(owner);
    assert!(server.connect().is_ok());
}

#[test]
fn global_cell_budget_cannot_be_exceeded_or_leaked() {
    let mut server = service();
    let doc = server.create_document("Budget");
    let ws = &doc.worksheets[0].id;
    let mut owners = Vec::new();
    let mut row = 0;
    while (row as usize) < MAX_SHEET_COLLAB_LOCKED_CELLS {
        let owner = server.connect().unwrap();
        let batch: Vec<_> = (0..MAX_SHEET_COLLAB_BATCH_CELLS)
            .map(|offset| CellAddress {
                row: row + u32::try_from(offset).unwrap(),
                column: 0,
            })
            .collect();
        let grant = server.begin_edit(owner, &doc.id, ws, &batch, 0, 0).unwrap();
        owners.push((owner, grant.id));
        row += u32::try_from(batch.len()).unwrap();
    }
    let next = server.connect().unwrap();
    let cell = CellAddress { row, column: 0 };
    assert_eq!(
        server.begin_edit(next, &doc.id, ws, &[cell], 0, 0),
        Err(Error::LockLimit)
    );
    let (owner, grant) = owners[0];
    server.cancel(owner, grant, 0).unwrap();
    assert!(server.begin_edit(next, &doc.id, ws, &[cell], 0, 0).is_ok());
}

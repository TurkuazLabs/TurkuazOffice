// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/src/services/sheet_collaboration_service.rs
// Amac: Ortak Sheet oturumlarinda hucre duzenleme kilitlerini ve yazma hakkini koordine eder
// Modul - FileType: Service - Rust
// Version: 0.13.4
// Aciklama: Sinirli lease, zaman asimi, atomik batch ve canonical revision kontrolu
// Bagimli Oldugu Katman: Service -> Config -> Repo

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

use turkuaz_office_core::DocumentId;

use crate::config::constants::{
    MAX_SHEET_COLLAB_BATCH_CELLS, MAX_SHEET_COLLAB_LOCKED_CELLS, MAX_SHEET_COLLAB_SESSIONS,
    MAX_SHEET_COLUMNS, MAX_SHEET_ROWS, SHEET_CELL_LEASE_TTL_MS,
};
use crate::repositories::sheet_document_repository::SheetDocumentRepository;
use crate::services::sheet_service::{SheetError, SheetService};
use crate::services::sheet_tko_service::SheetTkoPackageError;
use crate::services::sheet_types::{CellAddress, CellValue, SheetDocument, WorksheetId};
use crate::tools::sheet_id_tool::SheetIdTool;

// Only the authority issues these opaque in-process handles. They are not
// serialized, authentication credentials, or stable IDs across server restarts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EditSessionId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellLeaseId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellLeaseGrant {
    pub id: CellLeaseId,
    pub base_revision: u64,
    pub expires_at_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetCollaborationError {
    UnknownSession,
    SessionAlreadyEditing,
    SessionLimit,
    InvalidBatch,
    LockLimit,
    CellLocked,
    LeaseNotOwned,
    ClockRegression,
    ClockExhausted,
    IdentityExhausted,
    Sheet(SheetError),
}

impl From<SheetError> for SheetCollaborationError {
    fn from(error: SheetError) -> Self {
        Self::Sheet(error)
    }
}

type CellBatch = BTreeMap<CellAddress, Option<CellValue>>;

struct HeldLease {
    grant: CellLeaseGrant,
    document_id: DocumentId,
    worksheet_id: WorksheetId,
    baseline: CellBatch,
}

/// In-memory, single-authority domain service. The host must serialize calls
/// and supply its own monotonic milliseconds and authenticated session mapping.
/// The canonical SheetService is private: no unleased mutation path is exposed.
pub struct SheetCollaborationService<R, I>
where
    R: SheetDocumentRepository,
    I: SheetIdTool,
{
    sheet: SheetService<R, I>,
    sessions: HashSet<EditSessionId>,
    leases: HashMap<EditSessionId, HeldLease>,
    last_tick_ms: u64,
}

impl<R, I> SheetCollaborationService<R, I>
where
    R: SheetDocumentRepository,
    I: SheetIdTool,
{
    pub fn new(repository: R, id_tool: I) -> Self {
        Self {
            sheet: SheetService::new(repository, id_tool),
            sessions: HashSet::new(),
            leases: HashMap::new(),
            last_tick_ms: 0,
        }
    }

    // Trusted host lifecycle operations, not client authorization endpoints.
    pub fn create_document(&mut self, title: &str) -> SheetDocument {
        self.sheet.create_document(title)
    }

    pub fn load_tko(&mut self, bytes: &[u8]) -> Result<SheetDocument, SheetTkoPackageError> {
        self.sheet.load_tko(bytes)
    }

    pub fn snapshot(&self, document_id: &DocumentId) -> Option<SheetDocument> {
        self.sheet.get_document(document_id)
    }

    pub fn close_document(&mut self, document_id: &DocumentId) {
        self.leases
            .retain(|_, lease| &lease.document_id != document_id);
        self.sheet.close_document(document_id);
    }

    pub fn connect(&mut self) -> Result<EditSessionId, SheetCollaborationError> {
        if self.sessions.len() >= MAX_SHEET_COLLAB_SESSIONS {
            return Err(SheetCollaborationError::SessionLimit);
        }
        let session = EditSessionId(Self::next_id()?);
        self.sessions.insert(session);
        Ok(session)
    }

    pub fn disconnect(&mut self, session: EditSessionId) {
        self.leases.remove(&session);
        self.sessions.remove(&session);
    }

    // @dev-id TO-COLLAB-001
    // @purpose Acquire every requested cell before editing starts.
    // @reason Partial range grants would allow conflicting paste operations.
    // @contract A rejected acquisition changes neither document nor owned locks.
    pub fn begin_edit(
        &mut self,
        session: EditSessionId,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        addresses: &[CellAddress],
        expected_revision: u64,
        now_ms: u64,
    ) -> Result<CellLeaseGrant, SheetCollaborationError> {
        self.advance(now_ms)?;
        self.require_session(session)?;
        if self.leases.contains_key(&session) {
            return Err(SheetCollaborationError::SessionAlreadyEditing);
        }
        if addresses.is_empty() || addresses.len() > MAX_SHEET_COLLAB_BATCH_CELLS {
            return Err(SheetCollaborationError::InvalidBatch);
        }
        let unique: BTreeSet<_> = addresses.iter().copied().collect();
        if unique.len() != addresses.len() {
            return Err(SheetCollaborationError::InvalidBatch);
        }
        if unique
            .iter()
            .any(|cell| cell.row >= MAX_SHEET_ROWS || cell.column >= MAX_SHEET_COLUMNS)
        {
            return Err(SheetError::CellOutOfBounds.into());
        }
        let document = self
            .sheet
            .get_document(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        if document.revision != expected_revision {
            return Err(SheetError::RevisionConflict.into());
        }
        let worksheet = document
            .worksheets
            .iter()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;
        if self.leases.values().any(|lease| {
            &lease.document_id == document_id
                && &lease.worksheet_id == worksheet_id
                && unique.iter().any(|cell| lease.baseline.contains_key(cell))
        }) {
            return Err(SheetCollaborationError::CellLocked);
        }
        let held: usize = self.leases.values().map(|lease| lease.baseline.len()).sum();
        if held + unique.len() > MAX_SHEET_COLLAB_LOCKED_CELLS {
            return Err(SheetCollaborationError::LockLimit);
        }
        let expires_at_ms = Self::deadline(now_ms)?;
        let grant = CellLeaseGrant {
            id: CellLeaseId(Self::next_id()?),
            base_revision: document.revision,
            expires_at_ms,
        };
        let baseline = unique
            .into_iter()
            .map(|cell| (cell, worksheet.cells.get(&cell).cloned()))
            .collect();
        self.leases.insert(
            session,
            HeldLease {
                grant,
                document_id: document_id.clone(),
                worksheet_id: worksheet_id.clone(),
                baseline,
            },
        );
        Ok(grant)
    }

    pub fn renew(
        &mut self,
        session: EditSessionId,
        id: CellLeaseId,
        now_ms: u64,
    ) -> Result<CellLeaseGrant, SheetCollaborationError> {
        self.advance(now_ms)?;
        self.require_session(session)?;
        let expires_at_ms = Self::deadline(now_ms)?;
        let lease = self
            .leases
            .get_mut(&session)
            .filter(|lease| lease.grant.id == id)
            .ok_or(SheetCollaborationError::LeaseNotOwned)?;
        lease.grant.expires_at_ms = expires_at_ms;
        Ok(lease.grant)
    }

    pub fn cancel(
        &mut self,
        session: EditSessionId,
        id: CellLeaseId,
        now_ms: u64,
    ) -> Result<(), SheetCollaborationError> {
        self.advance(now_ms)?;
        self.require_session(session)?;
        if self
            .leases
            .get(&session)
            .is_none_or(|lease| lease.grant.id != id)
        {
            return Err(SheetCollaborationError::LeaseNotOwned);
        }
        self.leases.remove(&session);
        Ok(())
    }

    // @dev-id TO-COLLAB-002
    // @purpose Authorize and commit exactly the cells covered by a live lease.
    // @reason Unrelated cell changes may advance document revision while editing.
    // @contract A failed commit retains the lease; success releases it exactly once.
    pub fn commit(
        &mut self,
        session: EditSessionId,
        id: CellLeaseId,
        changes: BTreeMap<CellAddress, Option<CellValue>>,
        now_ms: u64,
    ) -> Result<SheetDocument, SheetCollaborationError> {
        self.commit_with(session, id, changes, now_ms, |_, _, _| Ok(()))
    }

    pub(super) fn commit_with<E>(
        &mut self,
        session: EditSessionId,
        id: CellLeaseId,
        changes: BTreeMap<CellAddress, Option<CellValue>>,
        now_ms: u64,
        before_publish: impl FnOnce(&SheetDocument, &WorksheetId, u64) -> Result<(), E>,
    ) -> Result<SheetDocument, E>
    where
        E: From<SheetCollaborationError> + From<SheetError>,
    {
        self.advance(now_ms)?;
        self.require_session(session)?;
        let lease = self
            .leases
            .get(&session)
            .filter(|lease| lease.grant.id == id)
            .ok_or(SheetCollaborationError::LeaseNotOwned)?;
        if !lease.baseline.keys().eq(changes.keys()) {
            return Err(SheetCollaborationError::InvalidBatch.into());
        }
        let document = self.sheet.apply_cell_batch_with(
            &lease.document_id,
            &lease.worksheet_id,
            &lease.baseline,
            changes,
            |document, revision| before_publish(document, &lease.worksheet_id, revision),
        )?;
        self.leases.remove(&session);
        Ok(document)
    }

    // Startup-only replay: no live session or lease can be reconstructed.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn replay_cell_batch(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        changes: BTreeMap<CellAddress, Option<CellValue>>,
        base_revision: u64,
        resulting_revision: u64,
    ) -> Result<SheetDocument, SheetError> {
        let document = self
            .sheet
            .get_document(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        if document.revision != base_revision {
            return Err(SheetError::RevisionConflict);
        }
        let worksheet = document
            .worksheets
            .iter()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;
        let expected = changes
            .keys()
            .map(|cell| (*cell, worksheet.cells.get(cell).cloned()))
            .collect();
        self.sheet.apply_cell_batch_with(
            document_id,
            worksheet_id,
            &expected,
            changes,
            |candidate, _| {
                if candidate.revision != resulting_revision {
                    return Err(SheetError::RevisionConflict);
                }
                Ok(())
            },
        )
    }

    pub fn lock_owner(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        address: CellAddress,
        now_ms: u64,
    ) -> Result<Option<EditSessionId>, SheetCollaborationError> {
        self.advance(now_ms)?;
        Ok(self.leases.iter().find_map(|(owner, lease)| {
            (&lease.document_id == document_id
                && &lease.worksheet_id == worksheet_id
                && lease.baseline.contains_key(&address))
            .then_some(*owner)
        }))
    }

    /// Called by the trusted host timer and before every lease operation.
    pub fn advance(&mut self, now_ms: u64) -> Result<(), SheetCollaborationError> {
        if now_ms < self.last_tick_ms {
            return Err(SheetCollaborationError::ClockRegression);
        }
        self.last_tick_ms = now_ms;
        self.leases
            .retain(|_, lease| lease.grant.expires_at_ms > now_ms);
        Ok(())
    }

    fn require_session(&self, session: EditSessionId) -> Result<(), SheetCollaborationError> {
        if !self.sessions.contains(&session) {
            return Err(SheetCollaborationError::UnknownSession);
        }
        Ok(())
    }

    fn deadline(now_ms: u64) -> Result<u64, SheetCollaborationError> {
        now_ms
            .checked_add(SHEET_CELL_LEASE_TTL_MS)
            .ok_or(SheetCollaborationError::ClockExhausted)
    }

    fn next_id() -> Result<u64, SheetCollaborationError> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        NEXT_ID
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| SheetCollaborationError::IdentityExhausted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repositories::sheet_document_repository::InMemorySheetDocumentRepository;
    use crate::tools::sheet_id_tool::SequentialSheetIdTool;

    #[test]
    fn canonical_batch_checks_all_baselines_and_records_one_inverse() {
        let mut sheet = SheetService::new(
            InMemorySheetDocumentRepository::new(),
            SequentialSheetIdTool::new(),
        );
        let doc = sheet.create_document("Batch");
        let ws = &doc.worksheets[0].id;
        let a = CellAddress { row: 0, column: 0 };
        let b = CellAddress { row: 0, column: 1 };
        let prior = CellValue::Number(4.0);
        let changed = sheet.set_cell(&doc.id, ws, b, prior.clone()).unwrap();
        let changes = BTreeMap::from([
            (a, Some(CellValue::Number(2.0))),
            (b, Some(CellValue::Number(3.0))),
        ]);
        let stale = BTreeMap::from([(a, None), (b, None)]);
        assert_eq!(
            sheet.apply_cell_batch(&doc.id, ws, &stale, changes.clone()),
            Err(SheetError::RevisionConflict)
        );
        assert_eq!(sheet.get_document(&doc.id), Some(changed));
        let expected = BTreeMap::from([(a, None), (b, Some(prior.clone()))]);
        let committed = sheet
            .apply_cell_batch(&doc.id, ws, &expected, changes)
            .unwrap();
        assert_eq!(committed.revision, 2);
        let undone = sheet.undo(&doc.id, committed.revision).unwrap();
        assert_eq!(undone.revision, 3);
        assert_eq!(undone.worksheets[0].cells, BTreeMap::from([(b, prior)]));
        let redone = sheet.redo(&doc.id, undone.revision).unwrap();
        assert_eq!(redone.revision, 4);
        assert_eq!(redone.worksheets[0].cells, committed.worksheets[0].cells);
    }

    #[test]
    fn failed_write_ahead_callback_keeps_revision_history_and_lease() {
        let mut server = SheetCollaborationService::new(
            InMemorySheetDocumentRepository::new(),
            SequentialSheetIdTool::new(),
        );
        let doc = server.create_document("Durable failure");
        let ws = &doc.worksheets[0].id;
        let cell = CellAddress { row: 0, column: 0 };
        let user = server.connect().unwrap();
        let lease = server.begin_edit(user, &doc.id, ws, &[cell], 0, 0).unwrap();
        let changes = BTreeMap::from([(cell, Some(CellValue::Number(8.0)))]);
        let failed: Result<SheetDocument, SheetCollaborationError> =
            server.commit_with(user, lease.id, changes.clone(), 0, |_, _, _| {
                Err(SheetCollaborationError::InvalidBatch)
            });
        assert_eq!(failed, Err(SheetCollaborationError::InvalidBatch));
        assert_eq!(server.snapshot(&doc.id), Some(doc.clone()));
        assert_eq!(server.lock_owner(&doc.id, ws, cell, 0), Ok(Some(user)));
        assert_eq!(
            server.commit(user, lease.id, changes, 0).unwrap().revision,
            1
        );
    }
}

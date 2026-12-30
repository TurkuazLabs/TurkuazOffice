// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/src/services/sheet_durable_collaboration_service.rs
// Amac: Yetkili host oturumu ve tekrar-guvenli kalici Sheet commit islemleri
// Modul - FileType: Service - Rust
// Version: 0.13.4
// Aciklama: Canonical lease + write-ahead journal, operation identity ve restart replay
// Bagimli Oldugu Katman: Service -> Repository -> Config

use std::collections::{BTreeMap, HashMap};
use std::fs::File;

use serde::{Deserialize, Serialize};
use turkuaz_office_core::DocumentId;
use turkuaz_office_core::tools::tko_archive_tool::TkoArchiveTool;
use turkuaz_office_core::tools::tko_yaml_tool::TkoYamlTool;

use crate::config::constants::{
    MAX_SHEET_COLLAB_BATCH_CELLS, SHEET_COLLAB_ID_HEX_LENGTH, SHEET_COLLAB_JOURNAL_HEADER,
    SHEET_COLLAB_JOURNAL_MAX_OPERATIONS, SHEET_COLLAB_JOURNAL_OPERATION,
    SHEET_COLLAB_JOURNAL_SNAPSHOT, SHEET_COLLAB_JOURNAL_VERSION, SHEET_COLLAB_PRINCIPAL_MAX_BYTES,
};
use crate::repositories::sheet_collaboration_journal::{CollaborationJournal, JournalError};
use crate::repositories::sheet_document_repository::InMemorySheetDocumentRepository;
use crate::services::sheet_collaboration_service::{
    CellLeaseGrant, CellLeaseId, EditSessionId, SheetCollaborationError, SheetCollaborationService,
};
use crate::services::sheet_service::SheetError;
use crate::services::sheet_tko_service::{SheetTkoPackageError, SheetTkoPackageService};
use crate::services::sheet_tko_types::ValueDto;
use crate::services::sheet_types::{CellAddress, CellValue, SheetDocument, WorksheetId};
use crate::tools::sheet_id_tool::SequentialSheetIdTool;

type Domain = SheetCollaborationService<InMemorySheetDocumentRepository, SequentialSheetIdTool>;
type Batch = BTreeMap<CellAddress, Option<CellValue>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentAccess {
    Read,
    Write,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationReceipt {
    pub sequence: u64,
    pub revision: u64,
    pub replayed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackupReceipt {
    pub bytes: u64,
    pub sequence: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DurableCollaborationError {
    InvalidIdentity,
    Unauthorized,
    OperationConflict,
    MissingLease,
    InvalidBatch,
    InvalidJournal,
    WrongDocument,
    Capacity,
    Journal(JournalError),
    Package(SheetTkoPackageError),
    Lease(SheetCollaborationError),
}

impl From<JournalError> for DurableCollaborationError {
    fn from(error: JournalError) -> Self {
        Self::Journal(error)
    }
}

impl From<SheetTkoPackageError> for DurableCollaborationError {
    fn from(error: SheetTkoPackageError) -> Self {
        Self::Package(error)
    }
}

impl From<SheetCollaborationError> for DurableCollaborationError {
    fn from(error: SheetCollaborationError) -> Self {
        Self::Lease(error)
    }
}

impl From<SheetError> for DurableCollaborationError {
    fn from(error: SheetError) -> Self {
        Self::Lease(error.into())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    version: u32,
    shared_id: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EditDto {
    row: u32,
    column: u32,
    value: Option<ValueDto>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OperationDto {
    sequence: u64,
    operation_id: String,
    principal: String,
    worksheet_id: String,
    base_revision: u64,
    revision: u64,
    edits: Vec<EditDto>,
}

struct Operation {
    sequence: u64,
    principal: String,
    worksheet_id: WorksheetId,
    base_revision: u64,
    revision: u64,
    changes: Batch,
}

impl Operation {
    fn receipt(&self, replayed: bool) -> OperationReceipt {
        OperationReceipt {
            sequence: self.sequence,
            revision: self.revision,
            replayed,
        }
    }

    fn encode(&self, id: &str) -> Result<Vec<u8>, DurableCollaborationError> {
        let dto = OperationDto {
            sequence: self.sequence,
            operation_id: id.to_owned(),
            principal: self.principal.clone(),
            worksheet_id: self.worksheet_id.as_str().to_owned(),
            base_revision: self.base_revision,
            revision: self.revision,
            edits: self
                .changes
                .iter()
                .map(|(address, value)| EditDto {
                    row: address.row,
                    column: address.column,
                    value: value.clone().map(ValueDto::from),
                })
                .collect(),
        };
        let data =
            TkoYamlTool::serialize(&dto).map_err(|_| DurableCollaborationError::InvalidJournal)?;
        TkoArchiveTool::encode(&[(SHEET_COLLAB_JOURNAL_OPERATION, &data)])
            .map_err(|_| DurableCollaborationError::Capacity)
    }

    fn decode(bytes: &[u8]) -> Result<(String, Self), DurableCollaborationError> {
        let mut entries =
            TkoArchiveTool::decode(bytes).map_err(|_| DurableCollaborationError::InvalidJournal)?;
        let data = entries
            .remove(SHEET_COLLAB_JOURNAL_OPERATION)
            .filter(|_| entries.is_empty())
            .ok_or(DurableCollaborationError::InvalidJournal)?;
        let dto: OperationDto = TkoYamlTool::deserialize(&data)
            .map_err(|_| DurableCollaborationError::InvalidJournal)?;
        if !valid_key(&dto.operation_id)
            || !valid_principal(&dto.principal)
            || dto.edits.is_empty()
            || dto.edits.len() > MAX_SHEET_COLLAB_BATCH_CELLS
        {
            return Err(DurableCollaborationError::InvalidJournal);
        }
        let mut changes = BTreeMap::new();
        for edit in dto.edits {
            let address = CellAddress {
                row: edit.row,
                column: edit.column,
            };
            if changes
                .insert(address, edit.value.map(CellValue::from))
                .is_some()
            {
                return Err(DurableCollaborationError::InvalidJournal);
            }
        }
        Ok((
            dto.operation_id,
            Self {
                sequence: dto.sequence,
                principal: dto.principal,
                worksheet_id: WorksheetId::new(dto.worksheet_id),
                base_revision: dto.base_revision,
                revision: dto.revision,
                changes,
            },
        ))
    }
}

struct AuthorizedSession {
    principal: String,
    access: DocumentAccess,
}

/// One shared workbook, one host authority. Authentication, global ID
/// allocation, ACL decisions, and file provisioning are trusted host duties.
/// This is not a network-facing API; clients cannot supply access decisions.
pub struct DurableSheetCollaborationService {
    inner: Domain,
    journal: CollaborationJournal,
    shared_id: String,
    document_id: DocumentId,
    sessions: HashMap<EditSessionId, AuthorizedSession>,
    operations: HashMap<String, Operation>,
}

impl DurableSheetCollaborationService {
    pub fn initialize(
        file: File,
        shared_id: &str,
        initial_tko: &[u8],
    ) -> Result<Self, DurableCollaborationError> {
        if !valid_key(shared_id) {
            return Err(DurableCollaborationError::InvalidIdentity);
        }
        let mut journal = CollaborationJournal::lock(file)?;
        if journal.read_frame()?.is_some() {
            return Err(DurableCollaborationError::InvalidJournal);
        }
        let mut inner = new_domain();
        let document = inner.load_tko(initial_tko)?;
        let header = TkoYamlTool::serialize(&Header {
            version: SHEET_COLLAB_JOURNAL_VERSION,
            shared_id: shared_id.to_owned(),
        })
        .map_err(|_| DurableCollaborationError::InvalidJournal)?;
        let frame = TkoArchiveTool::encode(&[
            (SHEET_COLLAB_JOURNAL_HEADER, &header),
            (SHEET_COLLAB_JOURNAL_SNAPSHOT, initial_tko),
        ])
        .map_err(|_| DurableCollaborationError::Capacity)?;
        journal.append(&frame)?;
        Ok(Self {
            inner,
            journal,
            shared_id: shared_id.to_owned(),
            document_id: document.id,
            sessions: HashMap::new(),
            operations: HashMap::new(),
        })
    }

    pub fn recover(file: File, shared_id: &str) -> Result<Self, DurableCollaborationError> {
        if !valid_key(shared_id) {
            return Err(DurableCollaborationError::InvalidIdentity);
        }
        let mut journal = CollaborationJournal::lock(file)?;
        let first = journal
            .read_frame()?
            .ok_or(DurableCollaborationError::InvalidJournal)?;
        let mut entries = TkoArchiveTool::decode(&first)
            .map_err(|_| DurableCollaborationError::InvalidJournal)?;
        let header = entries
            .remove(SHEET_COLLAB_JOURNAL_HEADER)
            .ok_or(DurableCollaborationError::InvalidJournal)?;
        let snapshot = entries
            .remove(SHEET_COLLAB_JOURNAL_SNAPSHOT)
            .filter(|_| entries.is_empty())
            .ok_or(DurableCollaborationError::InvalidJournal)?;
        let header: Header = TkoYamlTool::deserialize(&header)
            .map_err(|_| DurableCollaborationError::InvalidJournal)?;
        if header.version != SHEET_COLLAB_JOURNAL_VERSION {
            return Err(DurableCollaborationError::InvalidJournal);
        }
        if header.shared_id != shared_id {
            return Err(DurableCollaborationError::WrongDocument);
        }
        let mut inner = new_domain();
        let document = inner.load_tko(&snapshot)?;
        let mut operations = HashMap::new();
        while let Some(frame) = journal.read_frame()? {
            if operations.len() >= SHEET_COLLAB_JOURNAL_MAX_OPERATIONS {
                return Err(DurableCollaborationError::Capacity);
            }
            let (id, operation) = Operation::decode(&frame)?;
            if operation.sequence != operations.len() as u64 + 1 || operations.contains_key(&id) {
                return Err(DurableCollaborationError::InvalidJournal);
            }
            let recovered = inner
                .replay_cell_batch(
                    &document.id,
                    &operation.worksheet_id,
                    operation.changes.clone(),
                    operation.base_revision,
                    operation.revision,
                )
                .map_err(|_| DurableCollaborationError::InvalidJournal)?;
            SheetTkoPackageService::serialize(&recovered, env!("CARGO_PKG_VERSION"))?;
            operations.insert(id, operation);
        }
        journal.sync_recovered()?;
        Ok(Self {
            inner,
            journal,
            shared_id: shared_id.to_owned(),
            document_id: document.id,
            sessions: HashMap::new(),
            operations,
        })
    }

    pub fn advance(&mut self, now_ms: u64) -> Result<(), DurableCollaborationError> {
        self.journal.ensure_healthy()?;
        Ok(self.inner.advance(now_ms)?)
    }

    /// Trusted maintenance only; includes all acknowledged operations and receipts.
    pub fn backup_to(
        &mut self,
        destination: File,
    ) -> Result<BackupReceipt, DurableCollaborationError> {
        let bytes = self.journal.backup_to(destination)?;
        Ok(BackupReceipt {
            bytes,
            sequence: self.operations.len() as u64,
        })
    }

    pub fn shared_id(&self) -> &str {
        &self.shared_id
    }

    /// The host supplies its authenticated stable principal and granted access.
    /// Revocation must disconnect every corresponding host session.
    pub fn connect(
        &mut self,
        principal: &str,
        access: DocumentAccess,
    ) -> Result<EditSessionId, DurableCollaborationError> {
        self.journal.ensure_healthy()?;
        if !valid_principal(principal) {
            return Err(DurableCollaborationError::InvalidIdentity);
        }
        let session = self.inner.connect()?;
        self.sessions.insert(
            session,
            AuthorizedSession {
                principal: principal.to_owned(),
                access,
            },
        );
        Ok(session)
    }

    pub fn disconnect(&mut self, session: EditSessionId) {
        self.inner.disconnect(session);
        self.sessions.remove(&session);
    }

    pub fn snapshot(
        &self,
        session: EditSessionId,
    ) -> Result<SheetDocument, DurableCollaborationError> {
        self.authorize(session, false)?;
        self.inner
            .snapshot(&self.document_id)
            .ok_or(DurableCollaborationError::InvalidJournal)
    }

    pub fn begin_edit(
        &mut self,
        session: EditSessionId,
        worksheet_id: &WorksheetId,
        addresses: &[CellAddress],
        expected_revision: u64,
        now_ms: u64,
    ) -> Result<CellLeaseGrant, DurableCollaborationError> {
        self.authorize(session, true)?;
        Ok(self.inner.begin_edit(
            session,
            &self.document_id,
            worksheet_id,
            addresses,
            expected_revision,
            now_ms,
        )?)
    }

    pub fn renew(
        &mut self,
        session: EditSessionId,
        lease: CellLeaseId,
        now_ms: u64,
    ) -> Result<CellLeaseGrant, DurableCollaborationError> {
        self.authorize(session, true)?;
        Ok(self.inner.renew(session, lease, now_ms)?)
    }

    pub fn cancel(
        &mut self,
        session: EditSessionId,
        lease: CellLeaseId,
        now_ms: u64,
    ) -> Result<(), DurableCollaborationError> {
        self.authorize(session, true)?;
        Ok(self.inner.cancel(session, lease, now_ms)?)
    }

    pub fn lock_owner(
        &mut self,
        session: EditSessionId,
        worksheet_id: &WorksheetId,
        address: CellAddress,
        now_ms: u64,
    ) -> Result<Option<String>, DurableCollaborationError> {
        self.authorize(session, false)?;
        let owner = self
            .inner
            .lock_owner(&self.document_id, worksheet_id, address, now_ms)?;
        Ok(owner.and_then(|id| self.sessions.get(&id).map(|s| s.principal.clone())))
    }

    // @dev-id TO-COLLAB-005
    // @purpose Match retries to the original durable receipt, before applying new edits.
    // @reason Lost acknowledgments and expired leases must not duplicate operations.
    // @contract A foreign principal or changed request is never an idempotent retry.
    pub fn commit(
        &mut self,
        session: EditSessionId,
        lease: Option<CellLeaseId>,
        operation_id: &str,
        worksheet_id: &WorksheetId,
        changes: BTreeMap<CellAddress, Option<CellValue>>,
        now_ms: u64,
    ) -> Result<OperationReceipt, DurableCollaborationError> {
        let principal = self.authorize(session, true)?.principal.clone();
        if !valid_key(operation_id) {
            return Err(DurableCollaborationError::InvalidIdentity);
        }
        if changes.is_empty() || changes.len() > MAX_SHEET_COLLAB_BATCH_CELLS {
            return Err(DurableCollaborationError::InvalidBatch);
        }
        self.inner.advance(now_ms)?;
        if let Some(original) = self.operations.get(operation_id) {
            if original.principal != principal
                || &original.worksheet_id != worksheet_id
                || original.changes != changes
            {
                return Err(DurableCollaborationError::OperationConflict);
            }
            return Ok(original.receipt(true));
        }
        if self.operations.len() >= SHEET_COLLAB_JOURNAL_MAX_OPERATIONS {
            return Err(DurableCollaborationError::Capacity);
        }
        let lease = lease.ok_or(DurableCollaborationError::MissingLease)?;
        let mut operation = Operation {
            sequence: self.operations.len() as u64 + 1,
            principal,
            worksheet_id: worksheet_id.clone(),
            base_revision: 0,
            revision: 0,
            changes,
        };
        let journal = &mut self.journal;
        self.inner.commit_with(
            session,
            lease,
            operation.changes.clone(),
            now_ms,
            |candidate, actual_worksheet, base_revision| {
                if actual_worksheet != worksheet_id {
                    return Err(DurableCollaborationError::OperationConflict);
                }
                // Keep the acknowledged document within the canonical TKO limits.
                SheetTkoPackageService::serialize(candidate, env!("CARGO_PKG_VERSION"))?;
                operation.base_revision = base_revision;
                operation.revision = candidate.revision;
                journal.append(&operation.encode(operation_id)?)?;
                Ok(())
            },
        )?;
        let receipt = operation.receipt(false);
        self.operations.insert(operation_id.to_owned(), operation);
        Ok(receipt)
    }

    fn authorize(
        &self,
        session: EditSessionId,
        write: bool,
    ) -> Result<&AuthorizedSession, DurableCollaborationError> {
        self.journal.ensure_healthy()?;
        self.sessions
            .get(&session)
            .filter(|session| !write || session.access == DocumentAccess::Write)
            .ok_or(DurableCollaborationError::Unauthorized)
    }
}

fn new_domain() -> Domain {
    Domain::new(
        InMemorySheetDocumentRepository::new(),
        SequentialSheetIdTool::new(),
    )
}

// Opaque stable IDs allocated by the trusted host/operation origin, not paths.
// The caller must use a collision-resistant ID allocator; this only validates shape.
fn valid_key(value: &str) -> bool {
    value.len() == SHEET_COLLAB_ID_HEX_LENGTH
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && value.bytes().any(|byte| byte != b'0')
}

pub(super) fn valid_principal(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= SHEET_COLLAB_PRINCIPAL_MAX_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

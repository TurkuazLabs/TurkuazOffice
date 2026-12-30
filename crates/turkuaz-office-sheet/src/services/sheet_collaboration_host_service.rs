// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/src/services/sheet_collaboration_host_service.rs
// Amac: Guvenilir host belge kaydi, baglanti ve erisim yetkisi siniri
// Modul - FileType: Service - Rust
// Version: 0.13.4
// Aciklama: Process-ici otorite; istemci saat, principal veya ACL belirleyemez
// Bagimli Oldugu Katman: Service -> Config

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::config::constants::{
    MAX_SHEET_COLLAB_HOST_CONNECTIONS, MAX_SHEET_COLLAB_HOST_DOCUMENTS,
    MAX_SHEET_COLLAB_HOST_GRANTS_PER_DOCUMENT,
};
use crate::services::sheet_collaboration_service::{CellLeaseGrant, CellLeaseId, EditSessionId};
use crate::services::sheet_durable_collaboration_service::{
    BackupReceipt, DocumentAccess, DurableCollaborationError, DurableSheetCollaborationService,
    OperationReceipt, valid_principal,
};
use crate::services::sheet_types::{CellAddress, CellValue, SheetDocument, WorksheetId};

static NEXT_CONNECTION: AtomicU64 = AtomicU64::new(1);

/// Internal connection identity, never a network credential or client-supplied ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HostConnectionId(u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostCollaborationError {
    Unauthorized,
    NotOpen,
    UnknownDocument,
    DuplicateDocument,
    InvalidIdentity,
    Capacity,
    ClockExhausted,
    IdentityExhausted,
    Durable(DurableCollaborationError),
}

impl From<DurableCollaborationError> for HostCollaborationError {
    fn from(error: DurableCollaborationError) -> Self {
        Self::Durable(error)
    }
}

struct HostedDocument {
    service: DurableSheetCollaborationService,
    grants: HashMap<String, DocumentAccess>,
    sessions: HashMap<HostConnectionId, EditSessionId>,
}

/// Serialized, in-process trusted host boundary. Provisioning, ACL updates,
/// and attachment are admin/auth-adapter calls, not client RPCs.
/// The adapter must independently authenticate and bind each transport to its
/// own handle. No network listener, authentication or persistent ACL is implied.
pub struct SheetCollaborationHostService {
    started: Instant,
    documents: HashMap<String, HostedDocument>,
    connections: HashMap<HostConnectionId, String>,
}

impl Default for SheetCollaborationHostService {
    fn default() -> Self {
        Self::new()
    }
}

impl SheetCollaborationHostService {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            documents: HashMap::new(),
            connections: HashMap::new(),
        }
    }

    /// Trusted storage provisioner supplies an already opened private journal.
    pub fn initialize_document(
        &mut self,
        shared_id: &str,
        file: File,
        initial_tko: &[u8],
    ) -> Result<(), HostCollaborationError> {
        self.check_registration(shared_id)?;
        let service = DurableSheetCollaborationService::initialize(file, shared_id, initial_tko)?;
        self.register(service);
        Ok(())
    }

    /// Recovered documents start denied by default; reload trusted ACL first.
    pub fn recover_document(
        &mut self,
        shared_id: &str,
        file: File,
    ) -> Result<(), HostCollaborationError> {
        self.check_registration(shared_id)?;
        let service = DurableSheetCollaborationService::recover(file, shared_id)?;
        self.register(service);
        Ok(())
    }

    /// Trusted authentication adapter ONLY. Principal is already verified;
    /// this method validates its shape, not credentials.
    pub fn attach_authenticated(
        &mut self,
        principal: &str,
    ) -> Result<HostConnectionId, HostCollaborationError> {
        if !valid_principal(principal) {
            return Err(HostCollaborationError::InvalidIdentity);
        }
        if self.connections.len() >= MAX_SHEET_COLLAB_HOST_CONNECTIONS {
            return Err(HostCollaborationError::Capacity);
        }
        let id = NEXT_CONNECTION
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| HostCollaborationError::IdentityExhausted)?;
        let connection = HostConnectionId(id);
        self.connections.insert(connection, principal.to_owned());
        Ok(connection)
    }

    /// Trusted admin ONLY. A changed grant fences all sessions for this
    /// principal on this document, including active edits and old retries.
    pub fn set_access(
        &mut self,
        shared_id: &str,
        principal: &str,
        access: Option<DocumentAccess>,
    ) -> Result<(), HostCollaborationError> {
        if !valid_principal(principal) {
            return Err(HostCollaborationError::InvalidIdentity);
        }
        let document = self
            .documents
            .get_mut(shared_id)
            .ok_or(HostCollaborationError::UnknownDocument)?;
        let previous = document.grants.get(principal).copied();
        if previous == access {
            return Ok(());
        }
        if let Some(access) = access {
            if previous.is_none()
                && document.grants.len() >= MAX_SHEET_COLLAB_HOST_GRANTS_PER_DOCUMENT
            {
                return Err(HostCollaborationError::Capacity);
            }
            document.grants.insert(principal.to_owned(), access);
        } else {
            document.grants.remove(principal);
        }
        for (connection, connected_principal) in &self.connections {
            if connected_principal == principal
                && let Some(session) = document.sessions.remove(connection)
            {
                document.service.disconnect(session);
            }
        }
        Ok(())
    }

    pub fn open_document(
        &mut self,
        connection: HostConnectionId,
        shared_id: &str,
    ) -> Result<(), HostCollaborationError> {
        let principal = self
            .connections
            .get(&connection)
            .ok_or(HostCollaborationError::Unauthorized)?;
        let document = self
            .documents
            .get_mut(shared_id)
            .ok_or(HostCollaborationError::Unauthorized)?;
        let access = document
            .grants
            .get(principal)
            .copied()
            .ok_or(HostCollaborationError::Unauthorized)?;
        if let Entry::Vacant(entry) = document.sessions.entry(connection) {
            let session = document.service.connect(principal, access)?;
            entry.insert(session);
        }
        Ok(())
    }

    pub fn close_document(&mut self, connection: HostConnectionId, shared_id: &str) {
        if let Some(document) = self.documents.get_mut(shared_id)
            && let Some(session) = document.sessions.remove(&connection)
        {
            document.service.disconnect(session);
        }
    }

    pub fn disconnect(&mut self, connection: HostConnectionId) {
        self.connections.remove(&connection);
        for document in self.documents.values_mut() {
            if let Some(session) = document.sessions.remove(&connection) {
                document.service.disconnect(session);
            }
        }
    }

    pub fn snapshot(
        &mut self,
        connection: HostConnectionId,
        shared_id: &str,
    ) -> Result<SheetDocument, HostCollaborationError> {
        let (service, session) = self.authority(connection, shared_id, false)?;
        Ok(service.snapshot(session)?)
    }

    pub fn begin_edit(
        &mut self,
        connection: HostConnectionId,
        shared_id: &str,
        worksheet_id: &WorksheetId,
        addresses: &[CellAddress],
        expected_revision: u64,
    ) -> Result<CellLeaseGrant, HostCollaborationError> {
        let now = self.now()?;
        let (service, session) = self.authority(connection, shared_id, true)?;
        Ok(service.begin_edit(session, worksheet_id, addresses, expected_revision, now)?)
    }

    pub fn renew(
        &mut self,
        connection: HostConnectionId,
        shared_id: &str,
        lease: CellLeaseId,
    ) -> Result<CellLeaseGrant, HostCollaborationError> {
        let now = self.now()?;
        let (service, session) = self.authority(connection, shared_id, true)?;
        Ok(service.renew(session, lease, now)?)
    }

    pub fn cancel(
        &mut self,
        connection: HostConnectionId,
        shared_id: &str,
        lease: CellLeaseId,
    ) -> Result<(), HostCollaborationError> {
        let now = self.now()?;
        let (service, session) = self.authority(connection, shared_id, true)?;
        Ok(service.cancel(session, lease, now)?)
    }

    pub fn lock_owner(
        &mut self,
        connection: HostConnectionId,
        shared_id: &str,
        worksheet_id: &WorksheetId,
        address: CellAddress,
    ) -> Result<Option<String>, HostCollaborationError> {
        let now = self.now()?;
        let (service, session) = self.authority(connection, shared_id, false)?;
        Ok(service.lock_owner(session, worksheet_id, address, now)?)
    }

    // @dev-id TO-COLLAB-006
    // @purpose Route a durable commit using only the host-bound session and ACL.
    // @reason A remote caller must not choose its principal, access or clock.
    // @contract No session, revoked grant or foreign document can write.
    pub fn commit(
        &mut self,
        connection: HostConnectionId,
        shared_id: &str,
        lease: Option<CellLeaseId>,
        operation_id: &str,
        worksheet_id: &WorksheetId,
        changes: BTreeMap<CellAddress, Option<CellValue>>,
    ) -> Result<OperationReceipt, HostCollaborationError> {
        let now = self.now()?;
        let (service, session) = self.authority(connection, shared_id, true)?;
        Ok(service.commit(session, lease, operation_id, worksheet_id, changes, now)?)
    }

    /// Trusted admin backup; destination is provisioned outside the client API.
    pub fn backup_document(
        &mut self,
        shared_id: &str,
        destination: File,
    ) -> Result<BackupReceipt, HostCollaborationError> {
        let document = self
            .documents
            .get_mut(shared_id)
            .ok_or(HostCollaborationError::UnknownDocument)?;
        Ok(document.service.backup_to(destination)?)
    }

    /// Trusted maintenance tick; expiration also happens on lease operations.
    pub fn advance_document(&mut self, shared_id: &str) -> Result<(), HostCollaborationError> {
        let now = self.now()?;
        let document = self
            .documents
            .get_mut(shared_id)
            .ok_or(HostCollaborationError::UnknownDocument)?;
        Ok(document.service.advance(now)?)
    }

    fn check_registration(&self, shared_id: &str) -> Result<(), HostCollaborationError> {
        if self.documents.contains_key(shared_id) {
            return Err(HostCollaborationError::DuplicateDocument);
        }
        if self.documents.len() >= MAX_SHEET_COLLAB_HOST_DOCUMENTS {
            return Err(HostCollaborationError::Capacity);
        }
        Ok(())
    }

    fn register(&mut self, service: DurableSheetCollaborationService) {
        self.documents.insert(
            service.shared_id().to_owned(),
            HostedDocument {
                service,
                grants: HashMap::new(),
                sessions: HashMap::new(),
            },
        );
    }

    fn now(&self) -> Result<u64, HostCollaborationError> {
        u64::try_from(self.started.elapsed().as_millis())
            .map_err(|_| HostCollaborationError::ClockExhausted)
    }

    fn authority(
        &mut self,
        connection: HostConnectionId,
        shared_id: &str,
        write: bool,
    ) -> Result<(&mut DurableSheetCollaborationService, EditSessionId), HostCollaborationError>
    {
        let principal = self
            .connections
            .get(&connection)
            .ok_or(HostCollaborationError::Unauthorized)?;
        let document = self
            .documents
            .get_mut(shared_id)
            .ok_or(HostCollaborationError::Unauthorized)?;
        document
            .grants
            .get(principal)
            .filter(|access| !write || **access == DocumentAccess::Write)
            .ok_or(HostCollaborationError::Unauthorized)?;
        let session = document
            .sessions
            .get(&connection)
            .copied()
            .ok_or(HostCollaborationError::NotOpen)?;
        Ok((&mut document.service, session))
    }
}

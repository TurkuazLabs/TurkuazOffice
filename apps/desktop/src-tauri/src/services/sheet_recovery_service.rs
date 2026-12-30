// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/sheet_recovery_service.rs
// Amac: Sheet autosave icin session-owned TKO recovery snapshot uretimi
// Modul - Service Rust
// Version: 0.2.1
// Aciklama: Orijinal belgeye dokunmadan immutable package + metadata publication
// Bagimli Oldugu Katman: Service -> Tool

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use turkuaz_office_sheet::{SheetDocument, SheetTkoPackageError, SheetTkoPackageService};
use turkuaz_office_writer::config::constants::MAX_TKO_PACKAGE_BYTES;

use crate::config::constants::{
    MAX_RECOVERY_METADATA_BYTES, MAX_SHEET_RECOVERY_ID_BYTES, MAX_SHEET_RECOVERY_SCAN_ENTRIES,
    RECOVERY_MAX_AGE_SECONDS, RECOVERY_METADATA_EXTENSION, RECOVERY_SNAPSHOT_EXTENSION,
    RECOVERY_SNAPSHOT_HASH_VERSION, RECOVERY_SNAPSHOT_PREFIX,
};
use crate::tools::local_file_tool::{LocalFileError, LocalFileTool};
use crate::tools::recovery_metadata_tool::{RecoveryMetadataDiskDto, RecoveryMetadataTool};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetRecoveryError {
    DocumentNotFound,
    RevisionConflict,
    MetadataInvalid,
    CleanupRequired,
    InvalidSnapshotId,
    SnapshotNotFound,
    ScanLimitExceeded,
    SnapshotAlreadyOwned,
    File(LocalFileError),
    Package(SheetTkoPackageError),
}

impl From<LocalFileError> for SheetRecoveryError {
    fn from(error: LocalFileError) -> Self {
        Self::File(error)
    }
}

impl From<SheetTkoPackageError> for SheetRecoveryError {
    fn from(error: SheetTkoPackageError) -> Self {
        Self::Package(error)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetAutosaveReceipt {
    pub snapshot_id: String,
    pub revision: u64,
    pub previous_snapshot_cleared: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetRecoveryCandidate {
    pub snapshot_id: String,
    pub document_id: String,
    pub title: String,
    pub source_path: Option<String>,
    pub persisted_revision: u64,
    pub recovery_revision: u64,
    pub created_at_unix_ms: u64,
    pub past_retention_age: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetRecoveryScan {
    pub candidates: Vec<SheetRecoveryCandidate>,
    pub invalid_entries: usize,
}

struct OwnedSnapshot {
    id: String,
    revision: u64,
}

pub(crate) struct SheetRecoveryService {
    root: PathBuf,
    owned: HashMap<String, Vec<OwnedSnapshot>>,
}

impl SheetRecoveryService {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            owned: HashMap::new(),
        }
    }

    pub fn snapshot(
        &mut self,
        document: &SheetDocument,
        source_path: Option<&str>,
        persisted_revision: Option<u64>,
    ) -> Result<Option<SheetAutosaveReceipt>, SheetRecoveryError> {
        let revision = document.revision;
        let document_id = document.id.as_str();
        if persisted_revision.is_some_and(|saved| saved > revision) {
            return Err(SheetRecoveryError::MetadataInvalid);
        }
        if persisted_revision == Some(revision) || (persisted_revision.is_none() && revision == 0) {
            return Ok(None);
        }
        // Retain the latest complete snapshot if cleanup of its predecessor fails.
        // Do not produce an unbounded series of snapshots on repeated cleanup errors.
        if !self.prune_previous(document_id) {
            return Err(SheetRecoveryError::CleanupRequired);
        }
        if self
            .owned
            .get(document_id)
            .and_then(|items| items.last())
            .is_some_and(|item| item.revision == revision)
        {
            return Ok(None);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| SheetRecoveryError::MetadataInvalid)?;
        static NEXT_SNAPSHOT: AtomicU64 = AtomicU64::new(0);
        let sequence = NEXT_SNAPSHOT.fetch_add(1, Ordering::Relaxed);
        // Versioned IDs distinguish mandatory digests from legacy Sheet snapshots.
        let snapshot_id = format!(
            "{}-{}-{sequence}-{RECOVERY_SNAPSHOT_HASH_VERSION}",
            now.as_nanos(),
            std::process::id()
        );
        let package = SheetTkoPackageService::serialize(document, env!("CARGO_PKG_VERSION"))?;
        let metadata = RecoveryMetadataDiskDto {
            snapshot_id: snapshot_id.clone(),
            document_id: document_id.to_owned(),
            title: document.title.clone(),
            source_path: source_path.map(str::to_owned),
            persisted_revision: persisted_revision.unwrap_or(0),
            recovery_revision: revision,
            schema_version: document.schema_version.value(),
            created_at_unix_ms: u64::try_from(now.as_millis())
                .map_err(|_| SheetRecoveryError::MetadataInvalid)?,
            created_by_app_version: env!("CARGO_PKG_VERSION").to_owned(),
            package_sha256: Some(RecoveryMetadataTool::package_sha256(&package)),
        };
        let metadata = RecoveryMetadataTool::serialize(&metadata)
            .map_err(|_| SheetRecoveryError::MetadataInvalid)?;
        if metadata.len() as u64 > MAX_RECOVERY_METADATA_BYTES {
            return Err(SheetRecoveryError::MetadataInvalid);
        }

        LocalFileTool::create_directory_all(&self.root)?;
        let package_path = self.path(&snapshot_id, RECOVERY_SNAPSHOT_EXTENSION);
        let metadata_path = self.path(&snapshot_id, RECOVERY_METADATA_EXTENSION);
        LocalFileTool::write_safe_new(&package_path, &package)?;
        if let Err(error) = LocalFileTool::write_safe_new(&metadata_path, &metadata) {
            let _ = LocalFileTool::remove_file_if_exists(&package_path);
            return Err(error.into());
        }
        self.owned
            .entry(document_id.to_owned())
            .or_default()
            .push(OwnedSnapshot {
                id: snapshot_id.clone(),
                revision,
            });
        let previous_snapshot_cleared = self.prune_previous(document_id);
        Ok(Some(SheetAutosaveReceipt {
            snapshot_id,
            revision,
            previous_snapshot_cleared,
        }))
    }

    pub fn scan(&self) -> Result<SheetRecoveryScan, SheetRecoveryError> {
        let paths =
            LocalFileTool::list_directory_bounded(&self.root, MAX_SHEET_RECOVERY_SCAN_ENTRIES)?
                .ok_or(SheetRecoveryError::ScanLimitExceeded)?;
        let mut candidates = Vec::new();
        let mut invalid_entries = 0;
        for path in paths {
            if path.extension().and_then(|value| value.to_str())
                != Some(RECOVERY_METADATA_EXTENSION)
            {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|value| value.to_str())
                .and_then(|value| value.strip_prefix(RECOVERY_SNAPSHOT_PREFIX))
            else {
                invalid_entries += 1;
                continue;
            };
            if self.is_owned(id) {
                continue;
            }
            match self.read_candidate(id) {
                Ok((candidate, _)) => candidates.push(candidate),
                Err(_) => invalid_entries += 1,
            }
        }
        candidates.sort_by_key(|item| Reverse(item.created_at_unix_ms));
        Ok(SheetRecoveryScan {
            candidates,
            invalid_entries,
        })
    }

    pub fn restore_bytes(
        &self,
        snapshot_id: &str,
        expected_revision: u64,
    ) -> Result<Vec<u8>, SheetRecoveryError> {
        Self::validate_id(snapshot_id)?;
        if self.is_owned(snapshot_id) {
            return Err(SheetRecoveryError::SnapshotAlreadyOwned);
        }
        let (candidate, bytes) = self.read_candidate(snapshot_id)?;
        if candidate.recovery_revision != expected_revision {
            return Err(SheetRecoveryError::RevisionConflict);
        }
        // A recovered document is detached from its original file and has no saved baseline.
        // Never delete or change a snapshot potentially owned by another live process.
        Ok(bytes)
    }

    fn read_candidate(
        &self,
        id: &str,
    ) -> Result<(SheetRecoveryCandidate, Vec<u8>), SheetRecoveryError> {
        Self::validate_id(id)?;
        let metadata_path = self.path(id, RECOVERY_METADATA_EXTENSION);
        let package_path = self.path(id, RECOVERY_SNAPSHOT_EXTENSION);
        if !LocalFileTool::is_regular_file(&metadata_path)
            || !LocalFileTool::is_regular_file(&package_path)
        {
            return Err(SheetRecoveryError::SnapshotNotFound);
        }
        let root = LocalFileTool::canonicalize_directory(&self.root)?;
        for path in [&metadata_path, &package_path] {
            let canonical = LocalFileTool::canonicalize_file(path)?;
            if canonical.parent() != Some(root.as_path()) {
                return Err(SheetRecoveryError::MetadataInvalid);
            }
        }
        let metadata_bytes = LocalFileTool::read(&metadata_path, MAX_RECOVERY_METADATA_BYTES)?;
        let metadata = RecoveryMetadataTool::deserialize(&metadata_bytes)
            .map_err(|_| SheetRecoveryError::MetadataInvalid)?;
        let bytes = LocalFileTool::read(&package_path, MAX_TKO_PACKAGE_BYTES)?;
        // Verify the exact bytes before decoding. Legacy three-part IDs may
        // lack a digest; removing it from a versioned snapshot is invalid.
        match &metadata.package_sha256 {
            Some(expected) if *expected == RecoveryMetadataTool::package_sha256(&bytes) => {}
            None if id.split('-').count() == 3 => {}
            _ => return Err(SheetRecoveryError::MetadataInvalid),
        }
        let document = SheetTkoPackageService::deserialize(&bytes)?;
        if metadata.snapshot_id != id
            || metadata.document_id != document.id.as_str()
            || metadata.title != document.title
            || metadata.schema_version != document.schema_version.value()
            || metadata.recovery_revision != document.revision
            || metadata.persisted_revision >= metadata.recovery_revision
            || metadata.created_at_unix_ms == 0
            || (metadata.source_path.is_none() && metadata.persisted_revision != 0)
        {
            return Err(SheetRecoveryError::MetadataInvalid);
        }
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| SheetRecoveryError::MetadataInvalid)?
            .as_millis();
        let age_ms = now_ms.saturating_sub(u128::from(metadata.created_at_unix_ms));
        Ok((
            SheetRecoveryCandidate {
                snapshot_id: metadata.snapshot_id,
                document_id: metadata.document_id,
                title: metadata.title,
                source_path: metadata.source_path,
                persisted_revision: metadata.persisted_revision,
                recovery_revision: metadata.recovery_revision,
                created_at_unix_ms: metadata.created_at_unix_ms,
                past_retention_age: age_ms > u128::from(RECOVERY_MAX_AGE_SECONDS) * 1_000,
            },
            bytes,
        ))
    }

    fn validate_id(id: &str) -> Result<(), SheetRecoveryError> {
        let components: Vec<_> = id.split('-').collect();
        if id.len() > MAX_SHEET_RECOVERY_ID_BYTES
            || !components
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
            || !(components.len() == 3
                || (components.len() == 4
                    && components.last() == Some(&RECOVERY_SNAPSHOT_HASH_VERSION)))
        {
            return Err(SheetRecoveryError::InvalidSnapshotId);
        }
        Ok(())
    }

    fn is_owned(&self, id: &str) -> bool {
        self.owned
            .values()
            .flatten()
            .any(|snapshot| snapshot.id == id)
    }

    pub fn clear_document(&mut self, document_id: &str) -> bool {
        self.prune(document_id, false)
    }

    fn prune_previous(&mut self, document_id: &str) -> bool {
        self.prune(document_id, true)
    }

    fn prune(&mut self, document_id: &str, retain_latest: bool) -> bool {
        let Some(mut snapshots) = self.owned.remove(document_id) else {
            return true;
        };
        let retain = if retain_latest { snapshots.pop() } else { None };
        snapshots.retain(|snapshot| self.remove(snapshot).is_err());
        let cleared = snapshots.is_empty();
        snapshots.extend(retain);
        if !snapshots.is_empty() {
            self.owned.insert(document_id.to_owned(), snapshots);
        }
        cleared
    }

    fn remove(&self, snapshot: &OwnedSnapshot) -> Result<(), LocalFileError> {
        // Only paths generated by this service are removed. The source path is never used.
        LocalFileTool::remove_file_if_exists(
            &self.path(&snapshot.id, RECOVERY_METADATA_EXTENSION),
        )?;
        LocalFileTool::remove_file_if_exists(&self.path(&snapshot.id, RECOVERY_SNAPSHOT_EXTENSION))
    }

    fn path(&self, id: &str, extension: &str) -> PathBuf {
        self.root
            .join(format!("{RECOVERY_SNAPSHOT_PREFIX}{id}.{extension}"))
    }
}

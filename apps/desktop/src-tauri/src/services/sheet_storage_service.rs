// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/sheet_storage_service.rs
// Amac: Sheet native TKO local open/save akisinin IO sinirini saglar
// Modul - Service Rust
// Version: 0.13.3
// Aciklama: Bounded read, revision save baseline, lock ve safe publication
// Bagimli Oldugu Katman: Service -> Tool

use std::path::{Path, PathBuf};

use turkuaz_office_sheet::{SheetDocument, SheetTkoPackageError, SheetTkoPackageService};
use turkuaz_office_writer::config::constants::{MAX_TKO_PACKAGE_BYTES, TKO_FILE_EXTENSION};

use crate::config::constants::CURRENT_DIRECTORY_PATH;
use crate::tools::file_fingerprint_tool::{FileFingerprint, FileFingerprintTool};
use crate::tools::file_lock_tool::{FileLockError, FileLockLease, FileLockTool};
use crate::tools::local_file_tool::{LocalFileError, LocalFileTool};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetStorageError {
    InvalidExtension,
    DocumentNotFound,
    RevisionConflict,
    SaveAsRequired,
    SaveAsSamePath,
    UnsavedChanges,
    ExternalChangeConflict,
    Lock(FileLockError),
    File(LocalFileError),
    Package(SheetTkoPackageError),
}

impl From<LocalFileError> for SheetStorageError {
    fn from(error: LocalFileError) -> Self {
        Self::File(error)
    }
}

impl From<SheetTkoPackageError> for SheetStorageError {
    fn from(error: SheetTkoPackageError) -> Self {
        Self::Package(error)
    }
}

#[derive(Debug)]
pub(crate) struct SheetSavedFile {
    pub path: PathBuf,
    pub fingerprint: FileFingerprint,
    pub saved_revision: u64,
    lease: Option<FileLockLease>,
}

impl SheetSavedFile {
    fn acquire(path: PathBuf) -> Result<Self, SheetStorageError> {
        let lease = FileLockTool::acquire(&path).map_err(SheetStorageError::Lock)?;
        Ok(Self {
            path,
            fingerprint: FileFingerprintTool::from_bytes(&[]),
            saved_revision: 0,
            lease: Some(lease),
        })
    }

    pub fn verify_owner(&self) -> Result<(), SheetStorageError> {
        let lease = self
            .lease
            .as_ref()
            .ok_or(SheetStorageError::Lock(FileLockError::Locked))?;
        FileLockTool::verify_owner(lease).map_err(SheetStorageError::Lock)
    }

    pub fn release(&mut self) -> Result<(), SheetStorageError> {
        if let Some(lease) = self.lease.as_mut() {
            FileLockTool::release(lease).map_err(SheetStorageError::Lock)?;
            self.lease = None;
        }
        Ok(())
    }

    fn mark_saved(&mut self, revision: u64, bytes: &[u8]) {
        self.saved_revision = revision;
        self.fingerprint = FileFingerprintTool::from_bytes(bytes);
    }

    fn receipt(&self) -> SheetSaveReceipt {
        SheetSaveReceipt {
            path: self.path.to_string_lossy().into_owned(),
            revision: self.saved_revision,
            lock_owned: true,
            previous_lock_released: true,
            recovery_cleared: false,
        }
    }
}

impl Drop for SheetSavedFile {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetSaveReceipt {
    pub path: String,
    pub revision: u64,
    pub lock_owned: bool,
    pub previous_lock_released: bool,
    pub recovery_cleared: bool,
}

pub struct SheetStorageService;

impl SheetStorageService {
    pub(crate) fn read_native(
        path_text: &str,
    ) -> Result<(Vec<u8>, SheetSavedFile), SheetStorageError> {
        if path_text.trim().is_empty() {
            return Err(LocalFileError::InvalidPath.into());
        }
        let path = Path::new(path_text);
        if !Self::has_native_extension(path) {
            return Err(SheetStorageError::InvalidExtension);
        }
        let canonical = LocalFileTool::canonicalize_file(path)?;
        if !Self::has_native_extension(&canonical) {
            return Err(SheetStorageError::InvalidExtension);
        }
        let mut session = SheetSavedFile::acquire(canonical)?;
        let bytes = LocalFileTool::read(&session.path, MAX_TKO_PACKAGE_BYTES)?;
        session.verify_owner()?;
        session.fingerprint = FileFingerprintTool::from_bytes(&bytes);
        Ok((bytes, session))
    }

    pub(crate) fn resolve_save_path(path_text: &str) -> Result<PathBuf, SheetStorageError> {
        if path_text.trim().is_empty() {
            return Err(LocalFileError::InvalidPath.into());
        }
        let path = Path::new(path_text);
        if !Self::has_native_extension(path) {
            return Err(SheetStorageError::InvalidExtension);
        }
        let name = path.file_name().ok_or(LocalFileError::InvalidPath)?;
        let parent = path
            .parent()
            .filter(|value| !value.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(CURRENT_DIRECTORY_PATH));
        Ok(LocalFileTool::canonicalize_directory(parent)?.join(name))
    }

    pub(crate) fn save_existing(
        document: &SheetDocument,
        path: &Path,
        session: &mut SheetSavedFile,
    ) -> Result<SheetSaveReceipt, SheetStorageError> {
        if session.path != path {
            return Err(SheetStorageError::SaveAsRequired);
        }
        let bytes = SheetTkoPackageService::serialize(document, env!("CARGO_PKG_VERSION"))?;
        session.verify_owner()?;
        if !LocalFileTool::canonicalize_file(path).is_ok_and(|current| current == path)
            || !FileFingerprintTool::read(path, MAX_TKO_PACKAGE_BYTES)
                .is_ok_and(|actual| actual == session.fingerprint)
        {
            return Err(SheetStorageError::ExternalChangeConflict);
        }
        session.verify_owner()?;
        LocalFileTool::write_safe_replace(path, &bytes)?;
        session.mark_saved(document.revision, &bytes);
        Ok(session.receipt())
    }

    pub(crate) fn save_new(
        document: &SheetDocument,
        path: PathBuf,
    ) -> Result<(SheetSavedFile, SheetSaveReceipt), SheetStorageError> {
        let bytes = SheetTkoPackageService::serialize(document, env!("CARGO_PKG_VERSION"))?;
        let mut session = SheetSavedFile::acquire(path)?;
        session.verify_owner()?;
        LocalFileTool::write_safe_new(&session.path, &bytes)?;
        session.mark_saved(document.revision, &bytes);
        let receipt = session.receipt();
        Ok((session, receipt))
    }

    fn has_native_extension(path: &Path) -> bool {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case(TKO_FILE_EXTENSION))
    }
}

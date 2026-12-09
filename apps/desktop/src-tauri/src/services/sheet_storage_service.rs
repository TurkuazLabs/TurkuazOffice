// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/sheet_storage_service.rs
// Amac: Sheet native TKO local open/save akisinin IO sinirini saglar
// Modul - Service Rust
// Version: 0.3.0
// Aciklama: Bounded read, revision save baseline, lock ve safe publication
// Bagimli Oldugu Katman: Service -> Tool

use std::path::{Path, PathBuf};

use turkuaz_office_sheet::{SheetDocument, SheetTkoPackageError, SheetTkoPackageService};
use turkuaz_office_writer::config::constants::{MAX_TKO_PACKAGE_BYTES, TKO_FILE_EXTENSION};

use crate::config::constants::CURRENT_DIRECTORY_PATH;
use crate::tools::file_fingerprint_tool::{FileFingerprint, FileFingerprintTool};
use crate::tools::file_lock_tool::{FileLockError, FileLockTool};
use crate::tools::local_file_tool::{LocalFileError, LocalFileTool};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetStorageError {
    InvalidExtension,
    DocumentNotFound,
    RevisionConflict,
    SaveAsRequired,
    SaveAsSamePath,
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

#[derive(Clone, Debug)]
pub(crate) struct SheetSavedFile {
    pub path: PathBuf,
    pub fingerprint: FileFingerprint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetSaveReceipt {
    pub path: String,
    pub revision: u64,
    pub lock_released: bool,
}

pub struct SheetStorageService;

impl SheetStorageService {
    pub fn read_native(path_text: &str) -> Result<(Vec<u8>, String), SheetStorageError> {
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
        let bytes = LocalFileTool::read(&canonical, MAX_TKO_PACKAGE_BYTES)?;
        Ok((bytes, canonical.to_string_lossy().into_owned()))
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

    pub(crate) fn save(
        document: &SheetDocument,
        path: PathBuf,
        baseline: Option<&SheetSavedFile>,
    ) -> Result<(SheetSavedFile, SheetSaveReceipt), SheetStorageError> {
        if baseline.is_some_and(|file| file.path != path) {
            return Err(SheetStorageError::SaveAsRequired);
        }
        let bytes = SheetTkoPackageService::serialize(document, env!("CARGO_PKG_VERSION"))?;
        let lease = FileLockTool::acquire(&path).map_err(SheetStorageError::Lock)?;
        let result: Result<(), SheetStorageError> = if let Some(file) = baseline {
            match LocalFileTool::canonicalize_file(&path) {
                Ok(current) if current == path => {
                    match FileFingerprintTool::read(&path, MAX_TKO_PACKAGE_BYTES) {
                        Ok(actual) if actual == file.fingerprint => {
                            LocalFileTool::write_safe_replace(&path, &bytes).map_err(Into::into)
                        }
                        _ => Err(SheetStorageError::ExternalChangeConflict),
                    }
                }
                _ => Err(SheetStorageError::ExternalChangeConflict),
            }
        } else {
            LocalFileTool::write_safe_new(&path, &bytes).map_err(Into::into)
        };
        let lock_released = FileLockTool::release(&lease).is_ok();
        result?;
        let receipt = SheetSaveReceipt {
            path: path.to_string_lossy().into_owned(),
            revision: document.revision,
            lock_released,
        };
        let saved = SheetSavedFile {
            path,
            fingerprint: FileFingerprintTool::from_bytes(&bytes),
        };
        Ok((saved, receipt))
    }

    pub(crate) fn save_as(
        document: &SheetDocument,
        path: PathBuf,
        baseline: Option<&SheetSavedFile>,
    ) -> Result<(SheetSavedFile, SheetSaveReceipt), SheetStorageError> {
        if baseline.is_some_and(|file| file.path == path) {
            return Err(SheetStorageError::SaveAsSamePath);
        }
        // Reuse first-save publication: no existing destination is overwritten.
        // Source changes do not prevent recovery to a separate, unused path.
        Self::save(document, path, None)
    }

    fn has_native_extension(path: &Path) -> bool {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case(TKO_FILE_EXTENSION))
    }
}

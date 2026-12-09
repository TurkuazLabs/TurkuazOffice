// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/sheet_storage_service.rs
// Amac: Sheet native TKO local open akisinin IO sinirini saglar
// Modul - Service Rust
// Version: 0.1.0
// Aciklama: Extension, canonical path ve sinirli local byte read
// Bagimli Oldugu Katman: Service -> Tool

use std::path::Path;

use turkuaz_office_sheet::SheetTkoPackageError;
use turkuaz_office_writer::config::constants::{MAX_TKO_PACKAGE_BYTES, TKO_FILE_EXTENSION};

use crate::tools::local_file_tool::{LocalFileError, LocalFileTool};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetStorageError {
    InvalidExtension,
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

    fn has_native_extension(path: &Path) -> bool {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case(TKO_FILE_EXTENSION))
    }
}

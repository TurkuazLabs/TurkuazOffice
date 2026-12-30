// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/tools/recovery_path_tool.rs
// # 📌 Amac: Turkuaz Office recovery storage dizinini ortak Desktop state kokunden cozer
// # 📌 Modul - FileType: Tool - Rust
// # Version: 0.2.1
// # Aciklama: Recovery path mantigini AppStatePathTool uzerinden kurar ve platform path tekrarini engeller
// Bagimli Oldugu Katman: Tool -> Config

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::config::constants::{
    RECOVERY_DIRECTORY_NAME, RECOVERY_JOURNAL_DIRECTORY_NAME, SHEET_RECOVERY_DIRECTORY_NAME,
};
use crate::tools::app_state_path_tool::AppStatePathTool;
use crate::tools::recovery_journal_tool::JournalError;

pub struct RecoveryPathTool;

impl RecoveryPathTool {
    pub fn recovery_directory() -> PathBuf {
        AppStatePathTool::state_root().join(RECOVERY_DIRECTORY_NAME)
    }

    pub fn sheet_recovery_directory() -> PathBuf {
        Self::recovery_directory().join(SHEET_RECOVERY_DIRECTORY_NAME)
    }

    pub fn journal_preview_enabled(value: Option<&OsStr>) -> bool {
        value == Some(OsStr::new("1"))
    }

    // A dedicated preview directory under the existing OS state root.
    // No caller-supplied journal path and no migration of ordinary recovery.
    pub fn prepare_journal_preview_root(state_root: &Path) -> Result<PathBuf, JournalError> {
        if !state_root.is_absolute() {
            return Err(JournalError::InvalidFormat);
        }
        std::fs::create_dir_all(state_root).map_err(|_| JournalError::WriteFailed)?;
        if !std::fs::symlink_metadata(state_root)
            .map_err(|_| JournalError::ReadFailed)?
            .is_dir()
        {
            return Err(JournalError::ReadFailed);
        }
        let root = state_root.join(RECOVERY_JOURNAL_DIRECTORY_NAME);
        match std::fs::create_dir(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(JournalError::WriteFailed),
        }
        if !std::fs::symlink_metadata(&root)
            .map_err(|_| JournalError::ReadFailed)?
            .is_dir()
        {
            return Err(JournalError::ReadFailed);
        }
        Ok(root)
    }
}

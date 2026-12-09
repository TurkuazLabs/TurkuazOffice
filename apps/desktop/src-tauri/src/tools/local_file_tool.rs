// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/tools/local_file_tool.rs
// # 📌 Amac: Desktop yerel dosya okuma ve failure-safe replace yazma adaptorunu saglar
// # 📌 Modul - FileType: Tool - Rust
// # Version: 0.2.0
// # Aciklama: Package boyut limiti, directory/list/remove, temp write, flush, replace ve Windows rollback detaylarini kapsuller
// Bagimli Oldugu Katman: Tool -> Config

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::constants::{
    CURRENT_DIRECTORY_PATH, SAFE_SAVE_BACKUP_SUFFIX, SAFE_SAVE_TEMP_SUFFIX,
};
#[cfg(target_os = "windows")]
use crate::config::constants::{
    WINDOWS_UNC_PATH_PREFIX, WINDOWS_VERBATIM_PATH_PREFIX, WINDOWS_VERBATIM_UNC_PATH_PREFIX,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalFileError {
    InvalidPath,
    PackageTooLarge,
    ReadFailed,
    WriteFailed,
}

pub struct LocalFileTool;

impl LocalFileTool {
    pub fn create_directory_all(path: &Path) -> Result<(), LocalFileError> {
        fs::create_dir_all(path).map_err(|_| LocalFileError::WriteFailed)
    }

    pub fn directory_exists(path: &Path) -> bool {
        path.is_dir()
    }

    pub fn file_exists(path: &Path) -> bool {
        path.is_file()
    }

    pub fn canonicalize_file(path: &Path) -> Result<PathBuf, LocalFileError> {
        if !path.is_file() {
            return Err(LocalFileError::InvalidPath);
        }
        let canonical = fs::canonicalize(path).map_err(|_| LocalFileError::InvalidPath)?;
        Ok(Self::normalize_canonical_path(canonical))
    }

    pub fn canonicalize_directory(path: &Path) -> Result<PathBuf, LocalFileError> {
        if !path.is_dir() {
            return Err(LocalFileError::InvalidPath);
        }
        let canonical = fs::canonicalize(path).map_err(|_| LocalFileError::InvalidPath)?;
        Ok(Self::normalize_canonical_path(canonical))
    }

    #[cfg(target_os = "windows")]
    fn normalize_canonical_path(path: PathBuf) -> PathBuf {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(WINDOWS_VERBATIM_UNC_PATH_PREFIX) {
            return PathBuf::from(format!("{WINDOWS_UNC_PATH_PREFIX}{rest}"));
        }
        if let Some(rest) = text.strip_prefix(WINDOWS_VERBATIM_PATH_PREFIX) {
            return PathBuf::from(rest);
        }
        path
    }

    #[cfg(not(target_os = "windows"))]
    fn normalize_canonical_path(path: PathBuf) -> PathBuf {
        path
    }

    pub fn list_files_with_extension(
        directory: &Path,
        extension: &str,
    ) -> Result<Vec<PathBuf>, LocalFileError> {
        let entries = fs::read_dir(directory).map_err(|_| LocalFileError::ReadFailed)?;
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|_| LocalFileError::ReadFailed)?;
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .and_then(|value| value.to_str())
                    .is_some_and(|value| value.eq_ignore_ascii_case(extension))
            {
                files.push(path);
            }
        }
        Ok(files)
    }

    /// None indicates a bounded scan was exceeded; never return an incomplete inventory.
    pub fn list_directory_bounded(
        directory: &Path,
        max_entries: usize,
    ) -> Result<Option<Vec<PathBuf>>, LocalFileError> {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Some(Vec::new()));
            }
            Err(_) => return Err(LocalFileError::ReadFailed),
        };
        let mut paths = Vec::new();
        for entry in entries {
            if paths.len() >= max_entries {
                return Ok(None);
            }
            paths.push(entry.map_err(|_| LocalFileError::ReadFailed)?.path());
        }
        Ok(Some(paths))
    }

    pub fn is_regular_file(path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_file())
    }

    pub fn remove_file_if_exists(path: &Path) -> Result<(), LocalFileError> {
        if !path.exists() {
            return Ok(());
        }
        fs::remove_file(path).map_err(|_| LocalFileError::WriteFailed)
    }

    pub fn read(path: &Path, max_bytes: u64) -> Result<Vec<u8>, LocalFileError> {
        let metadata = fs::metadata(path).map_err(|_| LocalFileError::ReadFailed)?;
        if !metadata.is_file() {
            return Err(LocalFileError::InvalidPath);
        }
        if metadata.len() > max_bytes {
            return Err(LocalFileError::PackageTooLarge);
        }

        let file = File::open(path).map_err(|_| LocalFileError::ReadFailed)?;
        let mut bytes = Vec::with_capacity(metadata.len().min(usize::MAX as u64) as usize);
        file.take(max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|_| LocalFileError::ReadFailed)?;
        if bytes.len() as u64 > max_bytes {
            return Err(LocalFileError::PackageTooLarge);
        }
        Ok(bytes)
    }

    pub fn write_safe_replace(path: &Path, bytes: &[u8]) -> Result<(), LocalFileError> {
        Self::write_staged(path, bytes, true)
    }

    /// Publish a complete new file without replacing an existing path.
    /// Filesystems without hard-link support fail closed.
    pub fn write_safe_new(path: &Path, bytes: &[u8]) -> Result<(), LocalFileError> {
        Self::write_staged(path, bytes, false)
    }

    fn write_staged(path: &Path, bytes: &[u8], replace: bool) -> Result<(), LocalFileError> {
        let parent = path
            .parent()
            .filter(|value| !value.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(CURRENT_DIRECTORY_PATH));
        if !parent.is_dir() {
            return Err(LocalFileError::InvalidPath);
        }
        let file_name = path
            .file_name()
            .and_then(|value| value.to_str())
            .filter(|value| !value.is_empty())
            .ok_or(LocalFileError::InvalidPath)?;

        let operation_token = Self::operation_token()?;
        let temp_path =
            Self::sidecar_path(parent, file_name, &operation_token, SAFE_SAVE_TEMP_SUFFIX);
        let backup_path =
            Self::sidecar_path(parent, file_name, &operation_token, SAFE_SAVE_BACKUP_SUFFIX);

        let mut temp = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .map_err(|_| LocalFileError::WriteFailed)?;
        if temp.write_all(bytes).is_err() || temp.sync_all().is_err() {
            let _ = fs::remove_file(&temp_path);
            return Err(LocalFileError::WriteFailed);
        }
        drop(temp);

        let result = if replace {
            Self::replace_file(&temp_path, path, &backup_path)
        } else {
            fs::hard_link(&temp_path, path).map_err(|_| LocalFileError::WriteFailed)
        };
        if !replace || result.is_err() {
            let _ = fs::remove_file(&temp_path);
        }
        result
    }

    fn operation_token() -> Result<String, LocalFileError> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| LocalFileError::WriteFailed)?
            .as_nanos();
        Ok(format!("{}-{timestamp}", std::process::id()))
    }

    fn sidecar_path(
        parent: &Path,
        file_name: &str,
        operation_token: &str,
        suffix: &str,
    ) -> PathBuf {
        parent.join(format!(".{file_name}.{operation_token}.{suffix}"))
    }

    #[cfg(not(target_os = "windows"))]
    fn replace_file(
        temp_path: &Path,
        target_path: &Path,
        _backup_path: &Path,
    ) -> Result<(), LocalFileError> {
        fs::rename(temp_path, target_path).map_err(|_| LocalFileError::WriteFailed)
    }

    #[cfg(target_os = "windows")]
    fn replace_file(
        temp_path: &Path,
        target_path: &Path,
        backup_path: &Path,
    ) -> Result<(), LocalFileError> {
        if !target_path.exists() {
            return fs::rename(temp_path, target_path).map_err(|_| LocalFileError::WriteFailed);
        }

        fs::rename(target_path, backup_path).map_err(|_| LocalFileError::WriteFailed)?;
        match fs::rename(temp_path, target_path) {
            Ok(()) => {
                let _ = fs::remove_file(backup_path);
                Ok(())
            }
            Err(_) => {
                let _ = fs::rename(backup_path, target_path);
                Err(LocalFileError::WriteFailed)
            }
        }
    }
}

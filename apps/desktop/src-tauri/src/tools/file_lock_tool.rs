// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/tools/file_lock_tool.rs
// Amac: Turkuaz Office surecleri arasinda cooperative sidecar dosya kilidi saglar
// Modul - FileType: Tool - Rust
// Version: 0.13.3
// Aciklama: Windows gizli ve delete-on-close handle; diger platformlarda ownership kontrollu RAII
// Bagimli Oldugu Katman: Tool -> Config

#[cfg(not(windows))]
use std::fs;
use std::fs::{File, OpenOptions};
#[cfg(not(windows))]
use std::io::Read;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::constants::FILE_LOCK_SUFFIX;
#[cfg(not(windows))]
use crate::config::constants::MAX_FILE_LOCK_BYTES;
#[cfg(windows)]
use crate::config::constants::{
    WINDOWS_ERROR_DELETE_PENDING, WINDOWS_ERROR_SHARING_VIOLATION, WINDOWS_FILE_ATTRIBUTE_HIDDEN,
    WINDOWS_FILE_FLAG_DELETE_ON_CLOSE, WINDOWS_FILE_SHARE_NONE,
};

#[derive(Debug)]
pub struct FileLockLease {
    #[cfg(not(windows))]
    lock_path: PathBuf,
    #[cfg(not(windows))]
    token: String,
    handle: Option<File>,
}

impl Drop for FileLockLease {
    fn drop(&mut self) {
        let _ = FileLockTool::release(self);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileLockError {
    InvalidPath,
    Locked,
    ReadFailed,
    WriteFailed,
}

pub struct FileLockTool;

impl FileLockTool {
    pub fn acquire(target_path: &Path) -> Result<FileLockLease, FileLockError> {
        let lock_path = Self::lock_path(target_path)?;
        let token = Self::token()?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        // Never fall back to a persistent Windows sidecar if the filesystem
        // cannot provide the requested semantics. The exclusive handle also
        // prevents another process from renaming or deleting the live lock.
        #[cfg(windows)]
        options
            .attributes(WINDOWS_FILE_ATTRIBUTE_HIDDEN)
            .custom_flags(WINDOWS_FILE_FLAG_DELETE_ON_CLOSE)
            .share_mode(WINDOWS_FILE_SHARE_NONE);

        let mut file = match options.open(&lock_path) {
            Ok(file) => file,
            Err(error) if Self::is_lock_conflict(&error, &lock_path) => {
                return Err(FileLockError::Locked);
            }
            Err(_) => return Err(FileLockError::WriteFailed),
        };
        if file.write_all(token.as_bytes()).is_err() || file.sync_all().is_err() {
            // Windows removes the file on handle close, even after process
            // termination. On Unix don't remove an already replaced path.
            #[cfg(unix)]
            if Self::same_file(&file, &lock_path).unwrap_or(false) {
                let _ = fs::remove_file(&lock_path);
            }
            return Err(FileLockError::WriteFailed);
        }
        Ok(FileLockLease {
            #[cfg(not(windows))]
            lock_path,
            #[cfg(not(windows))]
            token,
            handle: Some(file),
        })
    }

    fn is_lock_conflict(error: &std::io::Error, path: &Path) -> bool {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            return true;
        }
        #[cfg(windows)]
        {
            // A delete-pending or exclusively held file can be reported as
            // a sharing violation rather than AlreadyExists.
            matches!(
                error.raw_os_error(),
                Some(WINDOWS_ERROR_SHARING_VIOLATION | WINDOWS_ERROR_DELETE_PENDING)
            ) || (error.kind() == std::io::ErrorKind::PermissionDenied
                && (path.try_exists().unwrap_or(false)
                    || path.parent().is_some_and(|parent| {
                        parent.read_dir().is_ok_and(|entries| {
                            entries
                                .filter_map(Result::ok)
                                .any(|entry| entry.path() == path)
                        })
                    })))
        }
        #[cfg(not(windows))]
        {
            let _ = path;
            false
        }
    }

    #[cfg(unix)]
    fn same_file(file: &File, path: &Path) -> Result<bool, FileLockError> {
        let held = file.metadata().map_err(|_| FileLockError::ReadFailed)?;
        let current = fs::symlink_metadata(path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                FileLockError::Locked
            } else {
                FileLockError::ReadFailed
            }
        })?;
        Ok(current.is_file() && current.dev() == held.dev() && current.ino() == held.ino())
    }

    pub fn verify_owner(lease: &FileLockLease) -> Result<(), FileLockError> {
        let held = lease.handle.as_ref().ok_or(FileLockError::Locked)?;
        #[cfg(windows)]
        {
            // The exclusive live handle is the ownership proof. Reopening
            // its path would itself be rejected by Windows sharing rules.
            held.metadata().map_err(|_| FileLockError::ReadFailed)?;
        }
        #[cfg(not(windows))]
        {
            #[cfg(unix)]
            if !Self::same_file(held, &lease.lock_path)? {
                return Err(FileLockError::Locked);
            }
            let file = File::open(&lease.lock_path).map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    FileLockError::Locked
                } else {
                    FileLockError::ReadFailed
                }
            })?;
            let mut token = String::new();
            file.take(MAX_FILE_LOCK_BYTES.saturating_add(1))
                .read_to_string(&mut token)
                .map_err(|_| FileLockError::ReadFailed)?;
            if token.len() as u64 > MAX_FILE_LOCK_BYTES {
                return Err(FileLockError::ReadFailed);
            }
            if token != lease.token {
                return Err(FileLockError::Locked);
            }
        }
        Ok(())
    }

    pub fn release(lease: &mut FileLockLease) -> Result<(), FileLockError> {
        if lease.handle.is_none() {
            return Ok(());
        }
        #[cfg(not(windows))]
        {
            match fs::symlink_metadata(&lease.lock_path) {
                Ok(_) => {
                    Self::verify_owner(lease)?;
                    fs::remove_file(&lease.lock_path).map_err(|_| FileLockError::WriteFailed)?;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(FileLockError::ReadFailed),
            }
        }
        // For Windows never unlink by path: the OS deletes exactly the
        // opened sidecar when its last handle closes.
        drop(lease.handle.take());
        Ok(())
    }

    pub fn lock_path(target_path: &Path) -> Result<PathBuf, FileLockError> {
        let parent = target_path.parent().ok_or(FileLockError::InvalidPath)?;
        let file_name = target_path
            .file_name()
            .and_then(|value| value.to_str())
            .filter(|value| !value.is_empty())
            .ok_or(FileLockError::InvalidPath)?;
        Ok(parent.join(format!(".{file_name}.{FILE_LOCK_SUFFIX}")))
    }

    fn token() -> Result<String, FileLockError> {
        let created_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| FileLockError::WriteFailed)?
            .as_nanos();
        static NEXT_TOKEN: AtomicU64 = AtomicU64::new(0);
        let sequence = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        Ok(format!("{}:{created_at}:{sequence}", std::process::id()))
    }
}

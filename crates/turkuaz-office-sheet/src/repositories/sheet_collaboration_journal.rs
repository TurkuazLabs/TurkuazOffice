// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/src/repositories/sheet_collaboration_journal.rs
// Amac: Host tarafinda tek yazicili, sinirli ve senkronize islem gunlugu
// Modul - FileType: Repository - Rust
// Version: 0.13.4
// Aciklama: Exclusive dosya tutamaci, frame siniri, sync ve fail-closed recovery
// Bagimli Oldugu Katman: Repository -> Config

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};

use turkuaz_office_core::config::constants::MAX_TKO_PACKAGE_BYTES;

use crate::config::constants::SHEET_COLLAB_JOURNAL_MAX_BYTES;

const LENGTH_BYTES: u64 = 8;
const FRAME_OVERHEAD: u64 = 2 * LENGTH_BYTES;
const BACKUP_BUFFER_BYTES: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JournalError {
    LockUnavailable,
    InvalidFile,
    Corrupt,
    Capacity,
    Io,
    Poisoned,
    BackupTargetNotEmpty,
    BackupVerificationFailed,
}

/// Host supplies an exclusively owned, read/write, non-append file in its
/// private, durably provisioned storage directory. No client paths are accepted.
pub(crate) struct CollaborationJournal {
    file: File,
    offset: u64,
    poisoned: bool,
}

impl CollaborationJournal {
    pub(crate) fn lock(file: File) -> Result<Self, JournalError> {
        if !file.metadata().map_err(|_| JournalError::Io)?.is_file() {
            return Err(JournalError::InvalidFile);
        }
        file.try_lock().map_err(|_| JournalError::LockUnavailable)?;
        if file.metadata().map_err(|_| JournalError::Io)?.len() > SHEET_COLLAB_JOURNAL_MAX_BYTES {
            return Err(JournalError::Capacity);
        }
        Ok(Self {
            file,
            offset: 0,
            poisoned: false,
        })
    }

    pub(crate) fn ensure_healthy(&self) -> Result<(), JournalError> {
        if self.poisoned {
            return Err(JournalError::Poisoned);
        }
        Ok(())
    }

    pub(crate) fn read_frame(&mut self) -> Result<Option<Vec<u8>>, JournalError> {
        let length = self.file.metadata().map_err(|_| JournalError::Io)?.len();
        if length > SHEET_COLLAB_JOURNAL_MAX_BYTES {
            return Err(JournalError::Capacity);
        }
        let remaining = length
            .checked_sub(self.offset)
            .ok_or(JournalError::Corrupt)?;
        if remaining == 0 {
            return Ok(None);
        }
        if remaining < FRAME_OVERHEAD {
            return Err(JournalError::Corrupt);
        }
        self.file
            .seek(SeekFrom::Start(self.offset))
            .map_err(|_| JournalError::Io)?;
        let mut header = [0; LENGTH_BYTES as usize];
        self.file
            .read_exact(&mut header)
            .map_err(|_| JournalError::Corrupt)?;
        let size = u64::from_le_bytes(header);
        if size == 0 || size > MAX_TKO_PACKAGE_BYTES || size > remaining - FRAME_OVERHEAD {
            return Err(JournalError::Corrupt);
        }
        let mut frame = vec![0; usize::try_from(size).map_err(|_| JournalError::Capacity)?];
        self.file
            .read_exact(&mut frame)
            .map_err(|_| JournalError::Corrupt)?;
        let mut footer = [0; LENGTH_BYTES as usize];
        self.file
            .read_exact(&mut footer)
            .map_err(|_| JournalError::Corrupt)?;
        if footer != header {
            return Err(JournalError::Corrupt);
        }
        self.offset += FRAME_OVERHEAD + size;
        Ok(Some(frame))
    }

    /// An ambiguous write/sync failure poisons the live authority; reopening
    /// validates the entire log. A torn/corrupt tail is never silently truncated.
    // @dev-id TO-COLLAB-004
    // @purpose Flush the complete transaction before any success acknowledgment.
    // @reason A lost reply must not permit an old operation to be applied twice.
    pub(crate) fn append(&mut self, frame: &[u8]) -> Result<(), JournalError> {
        self.ensure_healthy()?;
        let size = u64::try_from(frame.len()).map_err(|_| JournalError::Capacity)?;
        if size == 0 || size > MAX_TKO_PACKAGE_BYTES {
            return Err(JournalError::Capacity);
        }
        let end = self
            .offset
            .checked_add(size + FRAME_OVERHEAD)
            .filter(|end| *end <= SHEET_COLLAB_JOURNAL_MAX_BYTES)
            .ok_or(JournalError::Capacity)?;
        if self.file.metadata().map_err(|_| JournalError::Io)?.len() != self.offset {
            self.poisoned = true;
            return Err(JournalError::Corrupt);
        }
        let length = size.to_le_bytes();
        let result = (|| {
            self.file.seek(SeekFrom::Start(self.offset))?;
            self.file.write_all(&length)?;
            self.file.write_all(frame)?;
            self.file.write_all(&length)?;
            self.file.sync_all()
        })();
        if result.is_err() {
            self.poisoned = true;
            return Err(JournalError::Io);
        }
        self.offset = end;
        Ok(())
    }

    /// Copy a stable committed prefix to a trusted, new, private read/write file.
    /// Never overwrite an existing backup; a failed copy is not publishable.
    // @dev-id TO-COLLAB-007
    // @purpose Sync and verify a byte-identical recovery journal before publishing.
    // @reason A partial backup must not be mistaken for a restorable document.
    pub(crate) fn backup_to(&mut self, destination: File) -> Result<u64, JournalError> {
        self.ensure_healthy()?;
        if self.offset == 0
            || self.file.metadata().map_err(|_| JournalError::Io)?.len() != self.offset
        {
            self.poisoned = true;
            return Err(JournalError::Corrupt);
        }
        // Before locking, reject even aliases of the live nonempty journal.
        if destination.metadata().map_err(|_| JournalError::Io)?.len() != 0 {
            return Err(JournalError::BackupTargetNotEmpty);
        }
        let mut target = Self::lock(destination)?;
        if target.file.metadata().map_err(|_| JournalError::Io)?.len() != 0 {
            return Err(JournalError::BackupTargetNotEmpty);
        }
        self.file.sync_all().map_err(|_| JournalError::Io)?;
        self.file
            .seek(SeekFrom::Start(0))
            .map_err(|_| JournalError::Io)?;
        target
            .file
            .seek(SeekFrom::Start(0))
            .map_err(|_| JournalError::Io)?;
        let copied = std::io::copy(&mut (&mut self.file).take(self.offset), &mut target.file)
            .map_err(|_| JournalError::Io)?;
        if copied != self.offset
            || target.file.metadata().map_err(|_| JournalError::Io)?.len() != self.offset
        {
            return Err(JournalError::BackupVerificationFailed);
        }
        target.file.sync_all().map_err(|_| JournalError::Io)?;
        self.file
            .seek(SeekFrom::Start(0))
            .map_err(|_| JournalError::Io)?;
        target
            .file
            .seek(SeekFrom::Start(0))
            .map_err(|_| JournalError::Io)?;
        let mut source_bytes = [0; BACKUP_BUFFER_BYTES];
        let mut target_bytes = [0; BACKUP_BUFFER_BYTES];
        let mut remaining = self.offset;
        while remaining > 0 {
            let count = usize::try_from(remaining.min(BACKUP_BUFFER_BYTES as u64))
                .map_err(|_| JournalError::Capacity)?;
            self.file
                .read_exact(&mut source_bytes[..count])
                .map_err(|_| JournalError::Io)?;
            target
                .file
                .read_exact(&mut target_bytes[..count])
                .map_err(|_| JournalError::Io)?;
            if source_bytes[..count] != target_bytes[..count] {
                return Err(JournalError::BackupVerificationFailed);
            }
            remaining -= count as u64;
        }
        if self.file.metadata().map_err(|_| JournalError::Io)?.len() != self.offset {
            self.poisoned = true;
            return Err(JournalError::Corrupt);
        }
        Ok(copied)
    }

    /// Recovered complete frames are flushed before accepting an idempotent reply.
    pub(crate) fn sync_recovered(&self) -> Result<(), JournalError> {
        self.file.sync_all().map_err(|_| JournalError::Io)
    }
}

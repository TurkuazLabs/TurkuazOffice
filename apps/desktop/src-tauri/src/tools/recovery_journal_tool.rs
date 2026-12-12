// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/tools/recovery_journal_tool.rs
// # 📌 Amac: Sinirli recovery journal kayitlarini deterministik hash zinciri ile dogrular
// # 📌 Modul - FileType: Tool - Rust
// # Version: 0.1.6
// # Aciklama: Local journal persistence ve validation; henuz runtime replay baglantisi yoktur
// Bagimli Oldugu Katman: Tool -> Config

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use turkuaz_office_writer::tools::tko_yaml_tool::TkoYamlTool;

use crate::config::constants::{
    MAX_RECOVERY_JOURNAL_BYTES, MAX_RECOVERY_JOURNAL_DOCUMENT_ID_BYTES,
    MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES, MAX_RECOVERY_JOURNAL_RECEIPT_BYTES,
    MAX_RECOVERY_JOURNAL_RECORDS, MAX_RECOVERY_JOURNAL_SCAN_ENTRIES, RECOVERY_JOURNAL_DATA_SUFFIX,
    RECOVERY_JOURNAL_GENERATION_PREFIX, RECOVERY_JOURNAL_LOCK_FILE,
    RECOVERY_JOURNAL_RECEIPT_SUFFIX, RECOVERY_JOURNAL_SESSION_LOCK_FILE, RECOVERY_JOURNAL_VERSION,
};
use crate::tools::local_file_tool::LocalFileTool;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalAnchor {
    pub document_id: String,
    pub base_revision: u64,
    pub checkpoint_sha256: String,
}

// A receipt must be retained independently of the journal being checked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalHead {
    pub revision: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JournalReceipt {
    version: u32,
    anchor: JournalAnchor,
    head: JournalHead,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JournalRecord {
    sequence: u64,
    before_revision: u64,
    after_revision: u64,
    previous_sha256: String,
    payload: String,
    sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryJournal {
    version: u32,
    anchor: JournalAnchor,
    records: Vec<JournalRecord>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JournalError {
    InvalidAnchor,
    InvalidChain,
    HeadMismatch,
    RevisionConflict,
    GenerationConflict,
    Locked,
    LimitExceeded,
    InvalidFormat,
    ReadFailed,
    WriteFailed,
}

impl RecoveryJournal {
    pub fn new(anchor: JournalAnchor) -> Result<Self, JournalError> {
        let journal = Self {
            version: RECOVERY_JOURNAL_VERSION,
            anchor,
            records: Vec::new(),
        };
        journal.validate()?;
        Ok(journal)
    }

    pub fn append(&mut self, payload: String) -> Result<(), JournalError> {
        self.append_checked(self.head_revision(), payload)
    }

    pub fn append_checked(
        &mut self,
        expected_revision: u64,
        payload: String,
    ) -> Result<(), JournalError> {
        self.validate()?;
        if self.head_revision() != expected_revision {
            return Err(JournalError::RevisionConflict);
        }
        if self.records.len() >= MAX_RECOVERY_JOURNAL_RECORDS
            || payload.len() > MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES
        {
            return Err(JournalError::LimitExceeded);
        }
        if payload.is_empty() {
            return Err(JournalError::InvalidChain);
        }
        let before_revision = self.head_revision();
        let after_revision = before_revision
            .checked_add(1)
            .ok_or(JournalError::InvalidChain)?;
        let mut record = JournalRecord {
            sequence: self.records.len() as u64 + 1,
            before_revision,
            after_revision,
            previous_sha256: self.head_sha256().to_owned(),
            payload,
            sha256: String::new(),
        };
        record.sha256 = self.record_digest(&record);
        self.records.push(record);
        if let Err(error) = self.encoded() {
            let _ = self.records.pop();
            return Err(error);
        }
        Ok(())
    }

    pub fn head_revision(&self) -> u64 {
        self.records
            .last()
            .map_or(self.anchor.base_revision, |record| record.after_revision)
    }

    pub fn head_sha256(&self) -> &str {
        self.records
            .last()
            .map_or(self.anchor.checkpoint_sha256.as_str(), |record| {
                record.sha256.as_str()
            })
    }

    pub fn head(&self) -> JournalHead {
        JournalHead {
            revision: self.head_revision(),
            sha256: self.head_sha256().to_owned(),
        }
    }

    pub fn verify_head(&self, expected: &JournalHead) -> Result<(), JournalError> {
        self.validate()?;
        if &self.head() != expected {
            return Err(JournalError::HeadMismatch);
        }
        Ok(())
    }

    pub fn anchor(&self) -> &JournalAnchor {
        &self.anchor
    }

    pub fn verified_payloads(
        &self,
        expected: &JournalHead,
    ) -> Result<Vec<(u64, &str)>, JournalError> {
        self.verify_head(expected)?;
        Ok(self
            .records
            .iter()
            .map(|record| (record.after_revision, record.payload.as_str()))
            .collect())
    }

    pub fn validate(&self) -> Result<(), JournalError> {
        if self.version != RECOVERY_JOURNAL_VERSION {
            return Err(JournalError::InvalidFormat);
        }
        if self.anchor.document_id.is_empty()
            || self.anchor.document_id.len() > MAX_RECOVERY_JOURNAL_DOCUMENT_ID_BYTES
            || !Self::valid_digest(&self.anchor.checkpoint_sha256)
        {
            return Err(JournalError::InvalidAnchor);
        }
        if self.records.len() > MAX_RECOVERY_JOURNAL_RECORDS {
            return Err(JournalError::LimitExceeded);
        }
        let mut revision = self.anchor.base_revision;
        let mut previous = self.anchor.checkpoint_sha256.as_str();
        for (index, record) in self.records.iter().enumerate() {
            if record.payload.len() > MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES {
                return Err(JournalError::LimitExceeded);
            }
            if record.payload.is_empty()
                || record.sequence != index as u64 + 1
                || record.before_revision != revision
                || revision.checked_add(1) != Some(record.after_revision)
                || record.previous_sha256 != previous
                || record.sha256 != self.record_digest(record)
            {
                return Err(JournalError::InvalidChain);
            }
            revision = record.after_revision;
            previous = &record.sha256;
        }
        Ok(())
    }

    pub fn persist(&self, path: &Path) -> Result<(), JournalError> {
        self.validate()?;
        let bytes = self.encoded()?;
        LocalFileTool::write_safe_replace(path, &bytes).map_err(|_| JournalError::WriteFailed)
    }

    pub fn load(path: &Path, expected: &JournalAnchor) -> Result<Self, JournalError> {
        let bytes = LocalFileTool::read(path, MAX_RECOVERY_JOURNAL_BYTES)
            .map_err(|_| JournalError::ReadFailed)?;
        let journal: Self =
            TkoYamlTool::deserialize(&bytes).map_err(|_| JournalError::InvalidFormat)?;
        if &journal.anchor != expected {
            return Err(JournalError::InvalidAnchor);
        }
        journal.validate()?;
        Ok(journal)
    }

    pub fn load_verified(
        path: &Path,
        anchor: &JournalAnchor,
        head: &JournalHead,
    ) -> Result<Self, JournalError> {
        let journal = Self::load(path, anchor)?;
        journal.verify_head(head)?;
        Ok(journal)
    }

    // A single writer must own the journal path for this entire operation.
    // On I/O failure the caller must reload before retrying: the on-disk
    // state may have changed even if the read-back did not succeed.
    pub fn persist_verified(&self, path: &Path) -> Result<JournalHead, JournalError> {
        self.persist(path)?;
        let head = self.head();
        Self::load_verified(path, &self.anchor, &head)?;
        Ok(head)
    }

    // The root is dedicated to one checkpoint anchor. Hold an OS file
    // lock for publication; the lock file remains in place after release.
    // A failed publication never replaces an older committed generation.
    pub fn publish_generation(&self, root: &Path) -> Result<JournalHead, JournalError> {
        let _lock = Self::lock_generation_root(root)?;
        self.validate()?;
        let head = self.head();
        let (data_path, receipt_path) = Self::generation_paths(root, head.revision);
        if receipt_path.exists() {
            let existing = Self::load_generation(root, &self.anchor, head.revision)?;
            if existing != *self {
                return Err(JournalError::GenerationConflict);
            }
            return Ok(head);
        }
        if data_path.exists() {
            let existing = Self::load_verified(&data_path, &self.anchor, &head)?;
            if existing != *self {
                return Err(JournalError::GenerationConflict);
            }
        } else {
            self.persist_verified(&data_path)?;
        }

        let receipt = JournalReceipt {
            version: self.version,
            anchor: self.anchor.clone(),
            head: head.clone(),
        };
        let bytes = TkoYamlTool::serialize(&receipt).map_err(|_| JournalError::InvalidFormat)?;
        if bytes.len() as u64 > MAX_RECOVERY_JOURNAL_RECEIPT_BYTES {
            return Err(JournalError::LimitExceeded);
        }
        LocalFileTool::write_safe_replace(&receipt_path, &bytes)
            .map_err(|_| JournalError::WriteFailed)?;
        Self::load_generation(root, &self.anchor, head.revision)?;
        Ok(head)
    }

    pub fn load_generation(
        root: &Path,
        anchor: &JournalAnchor,
        revision: u64,
    ) -> Result<Self, JournalError> {
        let (data_path, receipt_path) = Self::generation_paths(root, revision);
        for path in [&data_path, &receipt_path] {
            if !std::fs::symlink_metadata(path)
                .map_err(|_| JournalError::ReadFailed)?
                .is_file()
            {
                return Err(JournalError::ReadFailed);
            }
        }
        let bytes = LocalFileTool::read(&receipt_path, MAX_RECOVERY_JOURNAL_RECEIPT_BYTES)
            .map_err(|_| JournalError::ReadFailed)?;
        let receipt: JournalReceipt =
            TkoYamlTool::deserialize(&bytes).map_err(|_| JournalError::InvalidFormat)?;
        if receipt.version != RECOVERY_JOURNAL_VERSION {
            return Err(JournalError::InvalidFormat);
        }
        if &receipt.anchor != anchor {
            return Err(JournalError::InvalidAnchor);
        }
        if receipt.head.revision != revision {
            return Err(JournalError::HeadMismatch);
        }
        Self::load_verified(&data_path, anchor, &receipt.head)
    }

    // Include data-only generations so the caller can report a newer
    // incomplete revision. Do not recurse, delete or follow directory links.
    pub fn generation_revisions(root: &Path) -> Result<Vec<u64>, JournalError> {
        if !std::fs::symlink_metadata(root)
            .map_err(|_| JournalError::ReadFailed)?
            .is_dir()
        {
            return Err(JournalError::ReadFailed);
        }
        let mut revisions = Vec::new();
        for (index, entry) in std::fs::read_dir(root)
            .map_err(|_| JournalError::ReadFailed)?
            .enumerate()
        {
            if index >= MAX_RECOVERY_JOURNAL_SCAN_ENTRIES {
                return Err(JournalError::LimitExceeded);
            }
            let entry = entry.map_err(|_| JournalError::ReadFailed)?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let Some(stem) = name.strip_prefix(RECOVERY_JOURNAL_GENERATION_PREFIX) else {
                continue;
            };
            let Some(number) = stem
                .strip_suffix(RECOVERY_JOURNAL_DATA_SUFFIX)
                .or_else(|| stem.strip_suffix(RECOVERY_JOURNAL_RECEIPT_SUFFIX))
            else {
                continue;
            };
            if let Ok(revision) = number.parse::<u64>()
                && revision.to_string() == number
            {
                revisions.push(revision);
            }
        }
        revisions.sort_unstable_by(|left, right| right.cmp(left));
        revisions.dedup();
        Ok(revisions)
    }

    // Require two newer verified descendants before retiring a generation.
    // This deliberately does not scan or delete unrelated or incomplete files.
    pub fn retire_generation(
        root: &Path,
        anchor: &JournalAnchor,
        obsolete_revision: u64,
        fallback_revision: u64,
        retained_head: &JournalHead,
    ) -> Result<(), JournalError> {
        let _lock = Self::lock_generation_root(root)?;
        if obsolete_revision >= fallback_revision || fallback_revision >= retained_head.revision {
            return Err(JournalError::RevisionConflict);
        }
        let obsolete = Self::load_generation(root, anchor, obsolete_revision)?;
        let fallback = Self::load_generation(root, anchor, fallback_revision)?;
        let retained = Self::load_generation(root, anchor, retained_head.revision)?;
        retained.verify_head(retained_head)?;
        if !fallback.records.starts_with(&obsolete.records)
            || !retained.records.starts_with(&fallback.records)
        {
            return Err(JournalError::GenerationConflict);
        }
        let (data, receipt) = Self::generation_paths(root, obsolete_revision);
        // Unpublish first. If removing data fails, it remains an orphan,
        // not a published recovery candidate. Never touch the two survivors.
        LocalFileTool::remove_file_if_exists(&receipt).map_err(|_| JournalError::WriteFailed)?;
        LocalFileTool::remove_file_if_exists(&data).map_err(|_| JournalError::WriteFailed)
    }

    pub fn lock_session_root(root: &Path) -> Result<File, JournalError> {
        Self::lock_root_file(root, RECOVERY_JOURNAL_SESSION_LOCK_FILE)
    }

    fn lock_generation_root(root: &Path) -> Result<File, JournalError> {
        Self::lock_root_file(root, RECOVERY_JOURNAL_LOCK_FILE)
    }

    fn lock_root_file(root: &Path, filename: &str) -> Result<File, JournalError> {
        if !std::fs::symlink_metadata(root)
            .map_err(|_| JournalError::ReadFailed)?
            .is_dir()
        {
            return Err(JournalError::ReadFailed);
        }
        let path = root.join(filename);
        match std::fs::symlink_metadata(&path) {
            Ok(metadata) if !metadata.is_file() => return Err(JournalError::ReadFailed),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(JournalError::ReadFailed),
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|_| JournalError::WriteFailed)?;
        lock.try_lock().map_err(|_| JournalError::Locked)?;
        Ok(lock)
    }

    fn generation_paths(root: &Path, revision: u64) -> (PathBuf, PathBuf) {
        let stem = format!("{RECOVERY_JOURNAL_GENERATION_PREFIX}{revision}");
        (
            root.join(format!("{stem}{RECOVERY_JOURNAL_DATA_SUFFIX}")),
            root.join(format!("{stem}{RECOVERY_JOURNAL_RECEIPT_SUFFIX}")),
        )
    }

    fn encoded(&self) -> Result<Vec<u8>, JournalError> {
        let bytes = TkoYamlTool::serialize(self).map_err(|_| JournalError::InvalidFormat)?;
        if bytes.len() as u64 > MAX_RECOVERY_JOURNAL_BYTES {
            return Err(JournalError::LimitExceeded);
        }
        Ok(bytes)
    }

    fn valid_digest(value: &str) -> bool {
        value.len() == 64
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }

    fn record_digest(&self, record: &JournalRecord) -> String {
        let mut hasher = Sha256::new();
        hasher.update(b"TurkuazOffice/RecoveryJournal");
        hasher.update(self.version.to_be_bytes());
        Self::hash_field(&mut hasher, self.anchor.document_id.as_bytes());
        hasher.update(self.anchor.base_revision.to_be_bytes());
        Self::hash_field(&mut hasher, self.anchor.checkpoint_sha256.as_bytes());
        hasher.update(record.sequence.to_be_bytes());
        hasher.update(record.before_revision.to_be_bytes());
        hasher.update(record.after_revision.to_be_bytes());
        Self::hash_field(&mut hasher, record.previous_sha256.as_bytes());
        Self::hash_field(&mut hasher, record.payload.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    fn hash_field(hasher: &mut Sha256, bytes: &[u8]) {
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor() -> JournalAnchor {
        JournalAnchor {
            document_id: "writer-test".to_owned(),
            base_revision: 7,
            checkpoint_sha256: "a".repeat(64),
        }
    }

    fn sample() -> RecoveryJournal {
        let mut journal = RecoveryJournal::new(anchor()).expect("anchor");
        for text in ["A🙂", "ç", "Z"] {
            journal.append(text.to_owned()).expect("append");
        }
        journal
    }

    #[test]
    fn chain_rejects_mutated_payload_anchor_revision_and_order() {
        let original = sample();
        assert_eq!(original.head_revision(), 10);
        let mut changed = original.clone();
        changed.records[0].payload = "different".to_owned();
        assert_eq!(changed.validate(), Err(JournalError::InvalidChain));
        let mut changed = original.clone();
        changed.anchor.checkpoint_sha256 = "b".repeat(64);
        assert_eq!(changed.validate(), Err(JournalError::InvalidChain));
        let mut changed = original.clone();
        changed.records[1].before_revision = 0;
        assert_eq!(changed.validate(), Err(JournalError::InvalidChain));
        let mut changed = original.clone();
        changed.records.swap(0, 1);
        assert_eq!(changed.validate(), Err(JournalError::InvalidChain));
        let mut changed = original.clone();
        let _ = changed.records.remove(1);
        assert_eq!(changed.validate(), Err(JournalError::InvalidChain));
        let mut changed = original;
        changed.version += 1;
        assert_eq!(changed.validate(), Err(JournalError::InvalidFormat));
    }

    #[test]
    fn independent_head_detects_tail_removal_and_stale_append() {
        let original = sample();
        let expected = original.head();
        let mut truncated = original.clone();
        let _ = truncated.records.pop();
        assert_eq!(truncated.validate(), Ok(()));
        assert_eq!(
            truncated.verify_head(&expected),
            Err(JournalError::HeadMismatch)
        );
        let mut changed = original.clone();
        assert_eq!(
            changed.append_checked(9, "stale".to_owned()),
            Err(JournalError::RevisionConflict)
        );
        assert_eq!(changed, original);
        changed
            .append_checked(10, "next".to_owned())
            .expect("next revision");
        assert_eq!(changed.head_revision(), 11);
        assert_eq!(
            changed.verify_head(&expected),
            Err(JournalError::HeadMismatch)
        );
    }

    #[test]
    fn rejects_overflow_and_oversized_payload_without_mutation() {
        let mut journal = sample();
        let before = journal.clone();
        assert_eq!(
            journal.append("x".repeat(MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES + 1)),
            Err(JournalError::LimitExceeded)
        );
        assert_eq!(journal, before);
        let mut exhausted = anchor();
        exhausted.base_revision = u64::MAX;
        let mut journal = RecoveryJournal::new(exhausted).expect("anchor");
        assert_eq!(
            journal.append("x".to_owned()),
            Err(JournalError::InvalidChain)
        );
        assert_eq!(journal.head_revision(), u64::MAX);
    }

    #[test]
    fn generation_receipt_preserves_previous_commit_and_rejects_conflicts() {
        let root = std::env::temp_dir().join(format!(
            "turkuaz-journal-generation-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir(&root).expect("root");
        let first = sample();
        let receipt = first.publish_generation(&root).expect("first generation");
        assert_eq!(first.publish_generation(&root), Ok(receipt));
        let mut next = first.clone();
        next.append_checked(10, "next".to_owned()).expect("append");
        let (data, head) = RecoveryJournal::generation_paths(&root, 11);
        next.persist(&data).expect("simulate data-only write");
        assert_eq!(
            RecoveryJournal::load_generation(&root, &anchor(), 11),
            Err(JournalError::ReadFailed)
        );
        assert_eq!(
            RecoveryJournal::load_generation(&root, &anchor(), 10),
            Ok(first.clone())
        );
        let mut conflicting = first.clone();
        conflicting
            .append_checked(10, "different".to_owned())
            .expect("conflicting edit");
        assert!(conflicting.publish_generation(&root).is_err());
        next.publish_generation(&root).expect("finish publication");
        assert_eq!(
            RecoveryJournal::load_generation(&root, &anchor(), 11),
            Ok(next)
        );
        assert_eq!(
            conflicting.publish_generation(&root),
            Err(JournalError::GenerationConflict)
        );
        first.persist(&data).expect("simulate rollback");
        assert_eq!(
            RecoveryJournal::load_generation(&root, &anchor(), 11),
            Err(JournalError::HeadMismatch)
        );
        std::fs::write(head, b"incomplete receipt").expect("corrupt receipt");
        assert!(RecoveryJournal::load_generation(&root, &anchor(), 11).is_err());
        assert_eq!(
            RecoveryJournal::load_generation(&root, &anchor(), 10),
            Ok(first)
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn publication_lock_and_retirement_preserve_two_verified_descendants() {
        let root = std::env::temp_dir().join(format!(
            "turkuaz-journal-retirement-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir(&root).expect("root");
        let first = sample();
        let lock = RecoveryJournal::lock_generation_root(&root).expect("lock");
        assert_eq!(first.publish_generation(&root), Err(JournalError::Locked));
        drop(lock);
        first.publish_generation(&root).expect("first");
        let mut second = first.clone();
        second.append("next".to_owned()).expect("append");
        second.publish_generation(&root).expect("second");
        let mut third = second.clone();
        third.append("last".to_owned()).expect("append");
        let head = third.publish_generation(&root).expect("third");
        let mut wrong = head.clone();
        wrong.sha256 = "b".repeat(64);
        assert_eq!(
            RecoveryJournal::retire_generation(&root, &anchor(), 10, 11, &wrong),
            Err(JournalError::HeadMismatch)
        );
        let lock = RecoveryJournal::lock_generation_root(&root).expect("lock");
        assert_eq!(
            RecoveryJournal::retire_generation(&root, &anchor(), 10, 11, &head),
            Err(JournalError::Locked)
        );
        drop(lock);
        assert_eq!(
            RecoveryJournal::load_generation(&root, &anchor(), 10),
            Ok(first)
        );
        RecoveryJournal::retire_generation(&root, &anchor(), 10, 11, &head)
            .expect("retire obsolete");
        assert_eq!(
            RecoveryJournal::load_generation(&root, &anchor(), 10),
            Err(JournalError::ReadFailed)
        );
        assert_eq!(
            RecoveryJournal::load_generation(&root, &anchor(), 11),
            Ok(second)
        );
        assert_eq!(
            RecoveryJournal::load_generation(&root, &anchor(), 12),
            Ok(third)
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn persists_reopens_and_rejects_wrong_anchor_or_corrupt_data() {
        let root = std::env::temp_dir().join(format!(
            "turkuaz-journal-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir(&root).expect("root");
        let path = root.join("journal.yml");
        let journal = sample();
        let head = journal.persist_verified(&path).expect("persist and verify");
        assert_eq!(
            RecoveryJournal::load_verified(&path, &anchor(), &head).expect("reopen"),
            journal
        );
        let mut truncated = journal.clone();
        let _ = truncated.records.pop();
        truncated.persist(&path).expect("valid truncated journal");
        assert_eq!(
            RecoveryJournal::load_verified(&path, &anchor(), &head),
            Err(JournalError::HeadMismatch)
        );
        journal.persist(&path).expect("restore journal");
        let mut wrong = anchor();
        wrong.document_id = "other".to_owned();
        assert_eq!(
            RecoveryJournal::load(&path, &wrong),
            Err(JournalError::InvalidAnchor)
        );
        std::fs::write(&path, b"incomplete").expect("corrupt");
        assert!(RecoveryJournal::load(&path, &anchor()).is_err());
        let limit = usize::try_from(MAX_RECOVERY_JOURNAL_BYTES).expect("file limit");
        std::fs::write(&path, vec![0; limit + 1]).expect("oversized");
        assert_eq!(
            RecoveryJournal::load(&path, &anchor()),
            Err(JournalError::ReadFailed)
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }
}

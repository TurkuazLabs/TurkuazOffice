// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/tools/recovery_journal_tool.rs
// # 📌 Amac: Sinirli recovery journal kayitlarini deterministik hash zinciri ile dogrular
// # 📌 Modul - FileType: Tool - Rust
// # Version: 0.1.0
// # Aciklama: Local journal persistence ve validation; henuz runtime replay baglantisi yoktur
// Bagimli Oldugu Katman: Tool -> Config

use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use turkuaz_office_writer::tools::tko_yaml_tool::TkoYamlTool;

use crate::config::constants::{
    MAX_RECOVERY_JOURNAL_BYTES, MAX_RECOVERY_JOURNAL_DOCUMENT_ID_BYTES,
    MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES, MAX_RECOVERY_JOURNAL_RECORDS, RECOVERY_JOURNAL_VERSION,
};
use crate::tools::local_file_tool::LocalFileTool;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalAnchor {
    pub document_id: String,
    pub base_revision: u64,
    pub checkpoint_sha256: String,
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
        self.validate()?;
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
        self.records.last().map_or(
            self.anchor.checkpoint_sha256.as_str(),
            |record| record.sha256.as_str(),
        )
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
        journal.persist(&path).expect("persist");
        assert_eq!(
            RecoveryJournal::load(&path, &anchor()).expect("reopen"),
            journal
        );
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

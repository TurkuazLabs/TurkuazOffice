// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/views/recovery_dto.rs
// # 📌 Amac: Recovery Service sonuclarini frontend icin read-only serializable DTO kontratina cevirir
// # 📌 Modul - FileType: View - Rust
// # Version: 0.2.3
// # Aciklama: Snapshot listesi, restore sonucu ve compare verisini implementation detayindan ayirir
// Bagimli Oldugu Katman: View

use serde::{Deserialize, Serialize};

use crate::services::writer_recovery_journal_service::{
    DiscoveredJournal, JournalSegmentDiscovery,
};
use crate::services::writer_recovery_service::{RecoveryComparison, RecoverySnapshot};
use crate::tools::recovery_journal_tool::{JournalError, JournalHead};
use crate::views::error_dto::DesktopErrorDto;
use crate::views::writer_dto::WriterDocumentDto;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverySnapshotDto {
    pub snapshot_id: String,
    pub document_id: String,
    pub title: String,
    pub source_path: Option<String>,
    pub persisted_revision: u64,
    pub recovery_revision: u64,
    pub created_at_unix_ms: u64,
    pub journal_degraded: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryRestoreDto {
    pub snapshot: RecoverySnapshotDto,
    pub document: WriterDocumentDto,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryComparisonDto {
    pub snapshot: RecoverySnapshotDto,
    pub recovery_plain_text: String,
    pub source_plain_text: Option<String>,
    pub source_revision: Option<u64>,
}

impl From<RecoverySnapshot> for RecoverySnapshotDto {
    fn from(value: RecoverySnapshot) -> Self {
        Self {
            snapshot_id: value.snapshot_id,
            document_id: value.document_id,
            title: value.title,
            source_path: value.source_path,
            persisted_revision: value.persisted_revision,
            recovery_revision: value.recovery_revision,
            created_at_unix_ms: value.created_at_unix_ms,
            journal_degraded: false,
        }
    }
}

impl From<RecoveryComparison> for RecoveryComparisonDto {
    fn from(value: RecoveryComparison) -> Self {
        Self {
            snapshot: value.snapshot.into(),
            recovery_plain_text: value.recovery_plain_text,
            source_plain_text: value.source_plain_text,
            source_revision: value.source_revision,
        }
    }
}

// Journal revisions are decimal strings across IPC to preserve u64 precision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JournalCandidateDto {
    pub document_id: String,
    pub title: String,
    pub revision: String,
    pub sha256: String,
    pub highest_seen_revision: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalSegmentDto {
    pub segment_id: String,
    pub candidate: Option<JournalCandidateDto>,
    pub error_code: Option<String>,
}

impl From<DiscoveredJournal> for JournalCandidateDto {
    fn from(value: DiscoveredJournal) -> Self {
        Self {
            document_id: value.document_id,
            title: value.title,
            revision: value.head.revision.to_string(),
            sha256: value.head.sha256,
            highest_seen_revision: value.highest_seen_revision.to_string(),
        }
    }
}

impl TryFrom<JournalCandidateDto> for DiscoveredJournal {
    type Error = JournalError;

    fn try_from(value: JournalCandidateDto) -> Result<Self, Self::Error> {
        let revision = parse_revision(&value.revision)?;
        let highest_seen_revision = parse_revision(&value.highest_seen_revision)?;
        if revision > highest_seen_revision
            || value.sha256.len() != 64
            || !value
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(JournalError::InvalidFormat);
        }
        Ok(Self {
            document_id: value.document_id,
            title: value.title,
            head: JournalHead {
                revision,
                sha256: value.sha256,
            },
            highest_seen_revision,
        })
    }
}

fn parse_revision(value: &str) -> Result<u64, JournalError> {
    let revision = value
        .parse::<u64>()
        .map_err(|_| JournalError::InvalidFormat)?;
    if revision.to_string() != value {
        return Err(JournalError::InvalidFormat);
    }
    Ok(revision)
}

impl TryFrom<JournalSegmentDiscovery> for JournalSegmentDto {
    type Error = JournalError;

    fn try_from(value: JournalSegmentDiscovery) -> Result<Self, Self::Error> {
        let segment_id = value
            .root
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(JournalError::InvalidFormat)?
            .to_owned();
        let (candidate, error_code) = match value.result {
            Ok(candidate) => (candidate.map(JournalCandidateDto::from), None),
            Err(error) => (None, Some(DesktopErrorDto::from(error).code)),
        };
        Ok(Self {
            segment_id,
            candidate,
            error_code,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_candidate_round_trips_large_revision_and_rejects_invalid_input() {
        let expected = DiscoveredJournal {
            document_id: "doc".to_owned(),
            title: "Turkuaz".to_owned(),
            head: JournalHead {
                revision: u64::MAX - 1,
                sha256: "a".repeat(64),
            },
            highest_seen_revision: u64::MAX,
        };
        let dto = JournalCandidateDto::from(expected.clone());
        assert_eq!(DiscoveredJournal::try_from(dto.clone()), Ok(expected));
        for revision in ["01", "-1", "18446744073709551616", " 1"] {
            let mut invalid = dto.clone();
            invalid.revision = revision.to_owned();
            assert_eq!(
                DiscoveredJournal::try_from(invalid),
                Err(JournalError::InvalidFormat)
            );
        }
        let mut invalid = dto.clone();
        invalid.highest_seen_revision = "0".to_owned();
        assert_eq!(
            DiscoveredJournal::try_from(invalid),
            Err(JournalError::InvalidFormat)
        );
        let mut invalid = dto;
        invalid.sha256 = "A".repeat(64);
        assert_eq!(
            DiscoveredJournal::try_from(invalid),
            Err(JournalError::InvalidFormat)
        );
    }

    #[test]
    fn journal_segment_dto_exposes_only_id_and_error_code() {
        let entry = JournalSegmentDiscovery {
            root: std::path::PathBuf::from("private").join("segment-1-2-3"),
            result: Err(JournalError::Locked),
        };
        let dto = JournalSegmentDto::try_from(entry).expect("dto");
        assert_eq!(dto.segment_id, "segment-1-2-3");
        assert!(dto.candidate.is_none());
        assert!(dto.error_code.is_some());
    }
}

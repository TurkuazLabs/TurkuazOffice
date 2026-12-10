// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/writer_recovery_journal_service.rs
// # 📌 Amac: Writer canonical revizyonlarini recovery journal ile deterministik yeniden yukler
// # 📌 Modul - FileType: Service - Rust
// # Version: 0.1.0
// # Aciklama: Sinirli TKO postimage replay; canli editor entegrasyonu henuz yoktur
// Bagimli Oldugu Katman: Service -> Tool -> Config

use turkuaz_office_writer::{TkoPackageService, WriterDocument};

use crate::config::constants::MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES;
use crate::tools::recovery_journal_tool::{JournalAnchor, JournalError, JournalHead, RecoveryJournal};
use crate::tools::recovery_metadata_tool::RecoveryMetadataTool;

pub struct WriterRecoveryJournalService;

impl WriterRecoveryJournalService {
    pub fn from_checkpoint(checkpoint: &[u8]) -> Result<RecoveryJournal, JournalError> {
        let document = Self::decode_package(checkpoint)?;
        RecoveryJournal::new(JournalAnchor {
            document_id: document.id.as_str().to_owned(),
            base_revision: document.revision,
            checkpoint_sha256: RecoveryMetadataTool::package_sha256(checkpoint),
        })
    }

    pub fn append_postimage(
        journal: &mut RecoveryJournal,
        checkpoint: &[u8],
        before: &WriterDocument,
        after: &WriterDocument,
    ) -> Result<JournalHead, JournalError> {
        let current = Self::replay(journal, checkpoint, &journal.head())?;
        if &current != before
            || before.revision.checked_add(1) != Some(after.revision)
            || before.id != after.id
            || before.schema_version != after.schema_version
        {
            return Err(JournalError::RevisionConflict);
        }
        let bytes = TkoPackageService::serialize(after, env!("CARGO_PKG_VERSION"))
            .map_err(|_| JournalError::InvalidFormat)?;
        if bytes.len() > MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES / 2 {
            return Err(JournalError::LimitExceeded);
        }
        if Self::decode_package(&bytes)? != *after {
            return Err(JournalError::InvalidFormat);
        }
        let payload = Self::encode_hex(&bytes);
        journal.append_checked(before.revision, payload)?;
        Ok(journal.head())
    }

    pub fn replay(
        journal: &RecoveryJournal,
        checkpoint: &[u8],
        expected_head: &JournalHead,
    ) -> Result<WriterDocument, JournalError> {
        let mut current = Self::decode_package(checkpoint)?;
        let anchor = journal.anchor();
        if anchor.document_id != current.id.as_str()
            || anchor.base_revision != current.revision
            || anchor.checkpoint_sha256 != RecoveryMetadataTool::package_sha256(checkpoint)
        {
            return Err(JournalError::InvalidAnchor);
        }
        for (revision, payload) in journal.verified_payloads(expected_head)? {
            let bytes = Self::decode_hex(payload)?;
            let next = Self::decode_package(&bytes)?;
            if next.id != current.id
                || next.schema_version != current.schema_version
                || next.revision != revision
                || current.revision.checked_add(1) != Some(revision)
            {
                return Err(JournalError::RevisionConflict);
            }
            current = next;
        }
        Ok(current)
    }

    fn decode_package(bytes: &[u8]) -> Result<WriterDocument, JournalError> {
        if bytes.len() as u64 > TkoPackageService::MAX_PACKAGE_BYTES {
            return Err(JournalError::LimitExceeded);
        }
        TkoPackageService::deserialize(bytes).map_err(|_| JournalError::InvalidFormat)
    }

    fn encode_hex(bytes: &[u8]) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut encoded = String::with_capacity(bytes.len() * 2);
        for &byte in bytes {
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 15)]));
        }
        encoded
    }

    fn decode_hex(payload: &str) -> Result<Vec<u8>, JournalError> {
        if payload.len() > MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES {
            return Err(JournalError::LimitExceeded);
        }
        if !payload.len().is_multiple_of(2) || !payload.is_ascii() {
            return Err(JournalError::InvalidFormat);
        }
        payload
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| {
                let pair = std::str::from_utf8(pair).map_err(|_| JournalError::InvalidFormat)?;
                u8::from_str_radix(pair, 16).map_err(|_| JournalError::InvalidFormat)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use turkuaz_office_writer::{
        Block, InMemoryWriterDocumentRepository, SequentialWriterIdTool, TextPosition,
        WriterCommand, WriterEditorService,
    };

    #[test]
    fn actual_writer_revisions_round_trip_with_generated_ids_and_undo() {
        let mut editor = WriterEditorService::new(
            InMemoryWriterDocumentRepository::new(),
            SequentialWriterIdTool::new(),
        );
        let initial = editor.create_document("Journal test");
        let checkpoint =
            TkoPackageService::serialize(&initial, "test").expect("checkpoint");
        let mut journal =
            WriterRecoveryJournalService::from_checkpoint(&checkpoint).expect("journal");
        let Block::Paragraph(paragraph) = &initial.sections[0].blocks[0] else {
            panic!("paragraph expected");
        };
        let edited = editor
            .execute(
                &initial.id,
                WriterCommand::InsertText {
                    position: TextPosition {
                        paragraph_id: paragraph.id.clone(),
                        run_id: paragraph.runs[0].id.clone(),
                        offset: 0,
                    },
                    text: "A🙂çB".to_owned(),
                },
            )
            .expect("insert");
        WriterRecoveryJournalService::append_postimage(
            &mut journal,
            &checkpoint,
            &initial,
            &edited,
        )
        .expect("record insert");
        let split = editor
            .execute_batch(
                &edited.id,
                &[WriterCommand::SplitParagraphAtOffset {
                    paragraph_id: paragraph.id.clone(),
                    offset: 2,
                }],
            )
            .expect("split");
        WriterRecoveryJournalService::append_postimage(&mut journal, &checkpoint, &edited, &split)
            .expect("record split");
        let undone = editor.undo(&split.id).expect("undo");
        let head = WriterRecoveryJournalService::append_postimage(
            &mut journal,
            &checkpoint,
            &split,
            &undone,
        )
        .expect("record undo");
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &checkpoint, &head),
            Ok(undone.clone())
        );
        let root = std::env::temp_dir().join(format!(
            "turkuaz-writer-replay-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir(&root).expect("root");
        journal.publish_generation(&root).expect("publish");
        let loaded = RecoveryJournal::load_generation(&root, journal.anchor(), head.revision)
            .expect("reload");
        assert_eq!(
            WriterRecoveryJournalService::replay(&loaded, &checkpoint, &head),
            Ok(undone)
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn rejects_wrong_checkpoint_stale_state_invalid_payload_and_limits() {
        let mut editor = WriterEditorService::new(
            InMemoryWriterDocumentRepository::new(),
            SequentialWriterIdTool::new(),
        );
        let initial = editor.create_document("Journal test");
        let checkpoint = TkoPackageService::serialize(&initial, "test").expect("checkpoint");
        let mut journal =
            WriterRecoveryJournalService::from_checkpoint(&checkpoint).expect("journal");
        let mut wrong = initial.clone();
        wrong.title = "Different".to_owned();
        let wrong_checkpoint = TkoPackageService::serialize(&wrong, "test").expect("wrong");
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &wrong_checkpoint, &journal.head()),
            Err(JournalError::InvalidAnchor)
        );
        let mut next = initial.clone();
        next.revision += 1;
        let before = journal.clone();
        assert_eq!(
            WriterRecoveryJournalService::append_postimage(
                &mut journal,
                &checkpoint,
                &wrong,
                &next,
            ),
            Err(JournalError::RevisionConflict)
        );
        next.revision += 1;
        assert_eq!(
            WriterRecoveryJournalService::append_postimage(
                &mut journal,
                &checkpoint,
                &initial,
                &next,
            ),
            Err(JournalError::RevisionConflict)
        );
        next.revision = initial.revision + 1;
        next.title = "x".repeat(MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES);
        assert!(WriterRecoveryJournalService::append_postimage(
            &mut journal,
            &checkpoint,
            &initial,
            &next,
        )
        .is_err());
        assert_eq!(journal, before);
        journal.append("not a package".to_owned()).expect("opaque record");
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &checkpoint, &journal.head()),
            Err(JournalError::InvalidFormat)
        );
    }
}

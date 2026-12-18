// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/writer_recovery_journal_service.rs
// # 📌 Amac: Writer canonical revizyonlarini recovery journal ile deterministik yeniden yukler
// # 📌 Modul - FileType: Service - Rust
// # Version: 0.1.11
// # Aciklama: Sinirli TKO replay ve opt-in kalici journal segmenti
// Bagimli Oldugu Katman: Service -> Tool -> Config

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use turkuaz_office_writer::services::tko_package_types::ParagraphDtoV1;
use turkuaz_office_writer::tools::tko_yaml_tool::TkoYamlTool;
use turkuaz_office_writer::{Block, Paragraph, TkoPackageService, WriterDocument};

use crate::config::constants::{
    MAX_RECOVERY_JOURNAL_DISCOVERY_ATTEMPTS, MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES,
    MAX_RECOVERY_JOURNAL_RECEIPT_BYTES, MAX_RECOVERY_JOURNAL_SCAN_ENTRIES,
    MAX_RECOVERY_JOURNAL_SEGMENTS, RECOVERY_JOURNAL_BLOCK_PREFIX, RECOVERY_JOURNAL_CHECKPOINT_FILE,
    RECOVERY_JOURNAL_PARAGRAPH_PREFIX, RECOVERY_JOURNAL_RUN_TEXT_PREFIX,
    RECOVERY_JOURNAL_SAVED_FILE, RECOVERY_JOURNAL_SEGMENT_PREFIX,
};
use crate::tools::local_file_tool::LocalFileTool;
use crate::tools::recovery_journal_tool::{
    JournalAnchor, JournalError, JournalHead, RecoveryJournal,
};
use crate::tools::recovery_metadata_tool::RecoveryMetadataTool;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ParagraphDelta {
    section_index: usize,
    block_index: usize,
    paragraph: ParagraphDtoV1,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RunTextDelta {
    section_index: usize,
    block_index: usize,
    run_index: usize,
    paragraph_id: String,
    run_id: String,
    start_byte: usize,
    end_byte: usize,
    inserted: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ParagraphSplice {
    section_index: usize,
    section_id: String,
    start: usize,
    removed_ids: Vec<String>,
    inserted: Vec<ParagraphDtoV1>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedJournalHead {
    anchor: JournalAnchor,
    head: JournalHead,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredJournal {
    pub document_id: String,
    pub title: String,
    pub head: JournalHead,
    pub highest_seen_revision: u64,
}

#[derive(Debug)]
pub struct JournalSegmentDiscovery {
    pub root: PathBuf,
    pub result: Result<Option<DiscoveredJournal>, JournalError>,
}

static SEGMENT_SEQUENCE: AtomicU64 = AtomicU64::new(0);

// Bounded bridge for an explicitly enabled desktop session. A persistent
// segment owns a new directory and never overwrites a previous checkpoint.
pub struct LiveWriterJournal {
    checkpoint: Vec<u8>,
    journal: RecoveryJournal,
    persistent_root: Option<PathBuf>,
    _session_lock: Option<File>,
    managed_recent_revisions: Option<[Option<u64>; 2]>,
}

impl LiveWriterJournal {
    pub fn begin(document: &WriterDocument) -> Result<Self, JournalError> {
        let checkpoint = TkoPackageService::serialize(document, env!("CARGO_PKG_VERSION"))
            .map_err(|_| JournalError::InvalidFormat)?;
        let journal = WriterRecoveryJournalService::from_checkpoint(&checkpoint)?;
        Ok(Self {
            checkpoint,
            journal,
            persistent_root: None,
            _session_lock: None,
            managed_recent_revisions: None,
        })
    }

    pub fn begin_persistent(document: &WriterDocument, root: &Path) -> Result<Self, JournalError> {
        let mut live = Self::begin(document)?;
        // Exclusive directory creation: an existing segment is never reused.
        std::fs::create_dir(root).map_err(|_| JournalError::WriteFailed)?;
        live._session_lock = Some(RecoveryJournal::lock_session_root(root)?);
        let path = root.join(RECOVERY_JOURNAL_CHECKPOINT_FILE);
        LocalFileTool::write_safe_replace(&path, &live.checkpoint)
            .map_err(|_| JournalError::WriteFailed)?;
        let bytes = LocalFileTool::read(&path, TkoPackageService::MAX_PACKAGE_BYTES)
            .map_err(|_| JournalError::ReadFailed)?;
        if bytes != live.checkpoint {
            return Err(JournalError::InvalidAnchor);
        }
        live.journal.publish_generation(root)?;
        live.persistent_root = Some(root.to_path_buf());
        Ok(live)
    }

    // Allocate only within a dedicated, existing parent. Count incomplete
    // directories too; reaching the cap must not trigger automatic deletion.
    pub fn begin_managed(document: &WriterDocument, parent: &Path) -> Result<Self, JournalError> {
        if !std::fs::symlink_metadata(parent)
            .map_err(|_| JournalError::ReadFailed)?
            .is_dir()
        {
            return Err(JournalError::ReadFailed);
        }
        let mut directories = 0;
        for (index, entry) in std::fs::read_dir(parent)
            .map_err(|_| JournalError::ReadFailed)?
            .enumerate()
        {
            if index >= MAX_RECOVERY_JOURNAL_SCAN_ENTRIES {
                return Err(JournalError::LimitExceeded);
            }
            let entry = entry.map_err(|_| JournalError::ReadFailed)?;
            if entry
                .file_type()
                .map_err(|_| JournalError::ReadFailed)?
                .is_dir()
            {
                directories += 1;
                if directories >= MAX_RECOVERY_JOURNAL_SEGMENTS {
                    return Err(JournalError::LimitExceeded);
                }
            }
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| JournalError::WriteFailed)?
            .as_nanos();
        let sequence = SEGMENT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let root = parent.join(format!(
            "{RECOVERY_JOURNAL_SEGMENT_PREFIX}{}-{timestamp}-{sequence}",
            std::process::id()
        ));
        let mut live = Self::begin_persistent(document, &root)?;
        live.managed_recent_revisions = Some([None, None]);
        Ok(live)
    }

    fn read_checkpoint(root: &Path) -> Result<Vec<u8>, JournalError> {
        let path = root.join(RECOVERY_JOURNAL_CHECKPOINT_FILE);
        if !std::fs::symlink_metadata(root)
            .map_err(|_| JournalError::ReadFailed)?
            .is_dir()
            || !std::fs::symlink_metadata(&path)
                .map_err(|_| JournalError::ReadFailed)?
                .is_file()
        {
            return Err(JournalError::ReadFailed);
        }
        LocalFileTool::read(&path, TkoPackageService::MAX_PACKAGE_BYTES)
            .map_err(|_| JournalError::ReadFailed)
    }

    pub fn reopen_generation(
        root: &Path,
        expected: &JournalHead,
    ) -> Result<WriterDocument, JournalError> {
        let checkpoint = Self::read_checkpoint(root)?;
        let base = WriterRecoveryJournalService::from_checkpoint(&checkpoint)?;
        let journal = RecoveryJournal::load_generation(root, base.anchor(), expected.revision)?;
        WriterRecoveryJournalService::replay(&journal, &checkpoint, expected)
    }

    // Discovery verifies receipts and replay, not independent rollback
    // evidence. It never loads the result into the live editor.
    pub fn discover_segment(root: &Path) -> Result<Option<DiscoveredJournal>, JournalError> {
        let _session = RecoveryJournal::lock_session_root(root)?;
        Ok(Self::discover_locked(root)?.map(|(candidate, _)| candidate))
    }

    // Revalidate the exact selection under the same session lock used by
    // discovery. Never silently substitute an earlier or later revision.
    pub fn recover_selected(
        root: &Path,
        expected: &DiscoveredJournal,
    ) -> Result<WriterDocument, JournalError> {
        let _session = RecoveryJournal::lock_session_root(root)?;
        let (candidate, document) =
            Self::discover_locked(root)?.ok_or(JournalError::HeadMismatch)?;
        if &candidate != expected {
            return Err(JournalError::HeadMismatch);
        }
        Ok(document)
    }

    fn discover_locked(
        root: &Path,
    ) -> Result<Option<(DiscoveredJournal, WriterDocument)>, JournalError> {
        let checkpoint = Self::read_checkpoint(root)?;
        let base = WriterRecoveryJournalService::from_checkpoint(&checkpoint)?;
        let revisions = RecoveryJournal::generation_revisions(root)?;
        let changed: Vec<_> = revisions
            .into_iter()
            .filter(|revision| *revision > base.anchor().base_revision)
            .collect();
        let Some(&highest_seen_revision) = changed.first() else {
            return Ok(None);
        };
        for revision in changed
            .into_iter()
            .take(MAX_RECOVERY_JOURNAL_DISCOVERY_ATTEMPTS)
        {
            let Ok(journal) = RecoveryJournal::load_generation(root, base.anchor(), revision)
            else {
                continue;
            };
            let head = journal.head();
            let Ok(document) = WriterRecoveryJournalService::replay(&journal, &checkpoint, &head)
            else {
                continue;
            };
            if revision == highest_seen_revision
                && Self::saved_head_matches(root, base.anchor(), &head)
            {
                return Ok(None);
            }
            return Ok(Some((
                DiscoveredJournal {
                    document_id: document.id.as_str().to_owned(),
                    title: document.title.clone(),
                    head,
                    highest_seen_revision,
                },
                document,
            )));
        }
        Err(JournalError::InvalidChain)
    }

    // A saved marker is only accepted for the exact verified head.
    // Invalid/missing markers leave the recovery candidate visible.
    fn saved_head_matches(root: &Path, anchor: &JournalAnchor, head: &JournalHead) -> bool {
        let path = root.join(RECOVERY_JOURNAL_SAVED_FILE);
        if !std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
            return false;
        }
        let Ok(bytes) = LocalFileTool::read(&path, MAX_RECOVERY_JOURNAL_RECEIPT_BYTES) else {
            return false;
        };
        let Ok(marker) = TkoYamlTool::deserialize::<SavedJournalHead>(&bytes) else {
            return false;
        };
        &marker.anchor == anchor && &marker.head == head
    }

    pub fn mark_saved(&self, saved: &WriterDocument) -> Result<(), JournalError> {
        let Some(root) = &self.persistent_root else {
            return Ok(());
        };
        let head = self.head();
        if Self::reopen_generation(root, &head)? != *saved
            || RecoveryJournal::generation_revisions(root)?.first() != Some(&head.revision)
        {
            return Err(JournalError::RevisionConflict);
        }
        let marker = SavedJournalHead {
            anchor: self.journal.anchor().clone(),
            head,
        };
        let bytes = TkoYamlTool::serialize(&marker).map_err(|_| JournalError::InvalidFormat)?;
        if bytes.len() as u64 > MAX_RECOVERY_JOURNAL_RECEIPT_BYTES {
            return Err(JournalError::LimitExceeded);
        }
        LocalFileTool::write_safe_replace(&root.join(RECOVERY_JOURNAL_SAVED_FILE), &bytes)
            .map_err(|_| JournalError::WriteFailed)?;
        if !Self::saved_head_matches(root, &marker.anchor, &marker.head) {
            return Err(JournalError::InvalidFormat);
        }
        Ok(())
    }

    // Accept only canonical managed segment names, never a caller path.
    pub fn managed_segment_path(parent: &Path, id: &str) -> Result<PathBuf, JournalError> {
        let suffix = id
            .strip_prefix(RECOVERY_JOURNAL_SEGMENT_PREFIX)
            .ok_or(JournalError::InvalidFormat)?;
        if suffix.split('-').count() != 3
            || !suffix.split('-').all(|part| {
                part.parse::<u128>()
                    .is_ok_and(|number| number.to_string() == part)
            })
        {
            return Err(JournalError::InvalidFormat);
        }
        if !std::fs::symlink_metadata(parent)
            .map_err(|_| JournalError::ReadFailed)?
            .is_dir()
        {
            return Err(JournalError::ReadFailed);
        }
        Ok(parent.join(id))
    }

    // The caller supplies a dedicated recovery parent, never a general
    // user document directory. Bound enumeration and retain per-segment errors.
    pub fn discover_segments(parent: &Path) -> Result<Vec<JournalSegmentDiscovery>, JournalError> {
        if !std::fs::symlink_metadata(parent)
            .map_err(|_| JournalError::ReadFailed)?
            .is_dir()
        {
            return Err(JournalError::ReadFailed);
        }
        let mut roots = Vec::new();
        for (index, entry) in std::fs::read_dir(parent)
            .map_err(|_| JournalError::ReadFailed)?
            .enumerate()
        {
            if index >= MAX_RECOVERY_JOURNAL_SCAN_ENTRIES {
                return Err(JournalError::LimitExceeded);
            }
            let entry = entry.map_err(|_| JournalError::ReadFailed)?;
            if !entry
                .file_type()
                .map_err(|_| JournalError::ReadFailed)?
                .is_dir()
            {
                continue;
            }
            let root = entry.path();
            match std::fs::symlink_metadata(root.join(RECOVERY_JOURNAL_CHECKPOINT_FILE)) {
                Ok(_) => roots.push(root),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Err(JournalError::ReadFailed),
            }
            if roots.len() > MAX_RECOVERY_JOURNAL_SEGMENTS {
                return Err(JournalError::LimitExceeded);
            }
        }
        roots.sort();
        Ok(roots
            .into_iter()
            .map(|root| JournalSegmentDiscovery {
                result: Self::discover_segment(&root),
                root,
            })
            .collect())
    }

    pub fn record(
        &mut self,
        before: &WriterDocument,
        after: &WriterDocument,
    ) -> Result<(), JournalError> {
        let mut candidate = self.journal.clone();
        let head = WriterRecoveryJournalService::append_revision(
            &mut candidate,
            &self.checkpoint,
            before,
            after,
        )?;
        if let Some(root) = &self.persistent_root {
            candidate.publish_generation(root)?;
            Self::verify_published_generation(root, &self.checkpoint, &candidate)?;
            // BURAK-RECOVERY-001: retire only a revision verified during this
            // managed session, after two verified descendants are durable.
            // A failed cleanup must never invalidate an acknowledged edit.
            if let Some(recent) = &mut self.managed_recent_revisions {
                if let [Some(obsolete), Some(fallback)] = *recent {
                    let _ = RecoveryJournal::retire_generation(
                        root,
                        candidate.anchor(),
                        obsolete,
                        fallback,
                        &head,
                    );
                }
                *recent = [recent[1], Some(head.revision)];
            }
        }
        self.journal = candidate;
        Ok(())
    }

    // append_revision already replays the old chain and validates the exact
    // new document. Re-read the checkpoint and complete published journal
    // instead of serializing and replaying every historical document again.
    // BURAK-RECOVERY-002: byte-identical anchor and structurally identical
    // verified journal are required; revision equality alone is insufficient.
    fn verify_published_generation(
        root: &Path,
        checkpoint: &[u8],
        candidate: &RecoveryJournal,
    ) -> Result<(), JournalError> {
        if Self::read_checkpoint(root)? != checkpoint {
            return Err(JournalError::InvalidAnchor);
        }
        let loaded =
            RecoveryJournal::load_generation(root, candidate.anchor(), candidate.head_revision())?;
        if &loaded != candidate {
            return Err(JournalError::InvalidFormat);
        }
        Ok(())
    }

    pub fn head(&self) -> JournalHead {
        self.journal.head()
    }

    pub fn verified_document(&self) -> Result<WriterDocument, JournalError> {
        WriterRecoveryJournalService::replay(&self.journal, &self.checkpoint, &self.head())
    }
}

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
        Self::validate_transition(journal, checkpoint, before, after)?;
        Self::append_full_postimage(journal, before, after)
    }

    // Prefer small text, paragraph or contiguous paragraph-splice records.
    // Unsupported structural changes retain the full-package fallback.
    pub fn append_revision(
        journal: &mut RecoveryJournal,
        checkpoint: &[u8],
        before: &WriterDocument,
        after: &WriterDocument,
    ) -> Result<JournalHead, JournalError> {
        Self::validate_transition(journal, checkpoint, before, after)?;
        if let Some(delta) = Self::paragraph_delta(before, after) {
            if let Some(patch) = Self::run_text_delta(before, after, &delta) {
                let bytes =
                    TkoYamlTool::serialize(&patch).map_err(|_| JournalError::InvalidFormat)?;
                let yaml = String::from_utf8(bytes).map_err(|_| JournalError::InvalidFormat)?;
                let payload = format!("{RECOVERY_JOURNAL_RUN_TEXT_PREFIX}{yaml}");
                if payload.len() <= MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES {
                    let decoded: RunTextDelta = TkoYamlTool::deserialize(yaml.as_bytes())
                        .map_err(|_| JournalError::InvalidFormat)?;
                    let reconstructed =
                        Self::apply_run_text_delta(before, decoded, after.revision)?;
                    if reconstructed != *after {
                        return Err(JournalError::InvalidFormat);
                    }
                    Self::validate_package(&reconstructed)?;
                    journal.append_checked(before.revision, payload)?;
                    return Ok(journal.head());
                }
            }
            let bytes = TkoYamlTool::serialize(&delta).map_err(|_| JournalError::InvalidFormat)?;
            let yaml = String::from_utf8(bytes).map_err(|_| JournalError::InvalidFormat)?;
            let payload = format!("{RECOVERY_JOURNAL_PARAGRAPH_PREFIX}{yaml}");
            if payload.len() <= MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES {
                // Validate the reconstructed document with the existing TKO
                // limits before publishing any new revision.
                let decoded: ParagraphDelta = TkoYamlTool::deserialize(yaml.as_bytes())
                    .map_err(|_| JournalError::InvalidFormat)?;
                let reconstructed = Self::apply_paragraph_delta(before, decoded, after.revision)?;
                if reconstructed != *after {
                    return Err(JournalError::InvalidFormat);
                }
                Self::validate_package(&reconstructed)?;
                journal.append_checked(before.revision, payload)?;
                return Ok(journal.head());
            }
        }
        if let Some(splice) = Self::paragraph_splice(before, after) {
            let bytes = TkoYamlTool::serialize(&splice).map_err(|_| JournalError::InvalidFormat)?;
            let yaml = String::from_utf8(bytes).map_err(|_| JournalError::InvalidFormat)?;
            let payload = format!("{RECOVERY_JOURNAL_BLOCK_PREFIX}{yaml}");
            if payload.len() <= MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES {
                let decoded: ParagraphSplice = TkoYamlTool::deserialize(yaml.as_bytes())
                    .map_err(|_| JournalError::InvalidFormat)?;
                let reconstructed = Self::apply_paragraph_splice(before, decoded, after.revision)?;
                if reconstructed != *after {
                    return Err(JournalError::InvalidFormat);
                }
                Self::validate_package(&reconstructed)?;
                journal.append_checked(before.revision, payload)?;
                return Ok(journal.head());
            }
        }
        Self::append_full_postimage(journal, before, after)
    }

    fn validate_transition(
        journal: &RecoveryJournal,
        checkpoint: &[u8],
        before: &WriterDocument,
        after: &WriterDocument,
    ) -> Result<(), JournalError> {
        let current = Self::replay(journal, checkpoint, &journal.head())?;
        if &current != before
            || before.revision.checked_add(1) != Some(after.revision)
            || before.id != after.id
            || before.schema_version != after.schema_version
        {
            return Err(JournalError::RevisionConflict);
        }
        Ok(())
    }

    fn append_full_postimage(
        journal: &mut RecoveryJournal,
        before: &WriterDocument,
        after: &WriterDocument,
    ) -> Result<JournalHead, JournalError> {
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
            let next = if let Some(yaml) = payload.strip_prefix(RECOVERY_JOURNAL_RUN_TEXT_PREFIX) {
                let patch: RunTextDelta = TkoYamlTool::deserialize(yaml.as_bytes())
                    .map_err(|_| JournalError::InvalidFormat)?;
                let candidate = Self::apply_run_text_delta(&current, patch, revision)?;
                Self::validate_package(&candidate)?;
                candidate
            } else if let Some(yaml) = payload.strip_prefix(RECOVERY_JOURNAL_PARAGRAPH_PREFIX) {
                let delta: ParagraphDelta = TkoYamlTool::deserialize(yaml.as_bytes())
                    .map_err(|_| JournalError::InvalidFormat)?;
                let candidate = Self::apply_paragraph_delta(&current, delta, revision)?;
                Self::validate_package(&candidate)?;
                candidate
            } else if let Some(yaml) = payload.strip_prefix(RECOVERY_JOURNAL_BLOCK_PREFIX) {
                let splice: ParagraphSplice = TkoYamlTool::deserialize(yaml.as_bytes())
                    .map_err(|_| JournalError::InvalidFormat)?;
                let candidate = Self::apply_paragraph_splice(&current, splice, revision)?;
                Self::validate_package(&candidate)?;
                candidate
            } else {
                let bytes = Self::decode_hex(payload)?;
                Self::decode_package(&bytes)?
            };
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

    fn paragraph_delta(before: &WriterDocument, after: &WriterDocument) -> Option<ParagraphDelta> {
        if before.sections.len() != after.sections.len() {
            return None;
        }
        let mut delta = None;
        for (section_index, (old_section, new_section)) in
            before.sections.iter().zip(&after.sections).enumerate()
        {
            if old_section.blocks.len() != new_section.blocks.len() {
                return None;
            }
            for (block_index, (old, new)) in old_section
                .blocks
                .iter()
                .zip(&new_section.blocks)
                .enumerate()
            {
                if old == new {
                    continue;
                }
                let (Block::Paragraph(old), Block::Paragraph(new)) = (old, new) else {
                    return None;
                };
                if delta.is_some() || old.id != new.id {
                    return None;
                }
                delta = Some(ParagraphDelta {
                    section_index,
                    block_index,
                    paragraph: ParagraphDtoV1::from(new),
                });
            }
        }
        let delta = delta?;
        // Exact equality ensures metadata, assets, page settings and every
        // other block are preserved; never silently omit a concurrent edit.
        let reconstructed =
            Self::apply_paragraph_delta(before, delta.clone(), after.revision).ok()?;
        (reconstructed == *after).then_some(delta)
    }

    fn run_text_delta(
        before: &WriterDocument,
        after: &WriterDocument,
        delta: &ParagraphDelta,
    ) -> Option<RunTextDelta> {
        let Block::Paragraph(old) = &before.sections[delta.section_index].blocks[delta.block_index]
        else {
            return None;
        };
        let Block::Paragraph(new) = &after.sections[delta.section_index].blocks[delta.block_index]
        else {
            return None;
        };
        if old.style != new.style || old.runs.len() != new.runs.len() {
            return None;
        }
        let mut patch = None;
        for (run_index, (old_run, new_run)) in old.runs.iter().zip(&new.runs).enumerate() {
            if old_run == new_run {
                continue;
            }
            if patch.is_some() || old_run.id != new_run.id || old_run.style != new_run.style {
                return None;
            }
            // Compare Unicode scalar values, recording UTF-8 byte boundaries.
            // Prefix and suffix cannot overlap, even for repeated characters.
            let prefix: usize = old_run
                .text
                .chars()
                .zip(new_run.text.chars())
                .take_while(|(left, right)| left == right)
                .map(|(character, _)| character.len_utf8())
                .sum();
            let suffix: usize = old_run.text[prefix..]
                .chars()
                .rev()
                .zip(new_run.text[prefix..].chars().rev())
                .take_while(|(left, right)| left == right)
                .map(|(character, _)| character.len_utf8())
                .sum();
            patch = Some(RunTextDelta {
                section_index: delta.section_index,
                block_index: delta.block_index,
                run_index,
                paragraph_id: old.id.as_str().to_owned(),
                run_id: old_run.id.as_str().to_owned(),
                start_byte: prefix,
                end_byte: old_run.text.len() - suffix,
                inserted: new_run.text[prefix..new_run.text.len() - suffix].to_owned(),
            });
        }
        let patch = patch?;
        let reconstructed =
            Self::apply_run_text_delta(before, patch.clone(), after.revision).ok()?;
        (reconstructed == *after).then_some(patch)
    }

    fn apply_run_text_delta(
        before: &WriterDocument,
        patch: RunTextDelta,
        revision: u64,
    ) -> Result<WriterDocument, JournalError> {
        let mut candidate = before.clone();
        let block = candidate
            .sections
            .get_mut(patch.section_index)
            .and_then(|section| section.blocks.get_mut(patch.block_index))
            .ok_or(JournalError::InvalidFormat)?;
        let Block::Paragraph(paragraph) = block else {
            return Err(JournalError::InvalidFormat);
        };
        if paragraph.id.as_str() != patch.paragraph_id {
            return Err(JournalError::InvalidFormat);
        }
        let run = paragraph
            .runs
            .get_mut(patch.run_index)
            .ok_or(JournalError::InvalidFormat)?;
        if run.id.as_str() != patch.run_id
            || patch.start_byte > patch.end_byte
            || !run.text.is_char_boundary(patch.start_byte)
            || !run.text.is_char_boundary(patch.end_byte)
        {
            return Err(JournalError::InvalidFormat);
        }
        run.text
            .replace_range(patch.start_byte..patch.end_byte, &patch.inserted);
        candidate.revision = revision;
        Ok(candidate)
    }

    fn paragraph_splice(
        before: &WriterDocument,
        after: &WriterDocument,
    ) -> Option<ParagraphSplice> {
        if before.sections.len() != after.sections.len() {
            return None;
        }
        let mut splice = None;
        for (section_index, (old, new)) in before.sections.iter().zip(&after.sections).enumerate() {
            if old == new {
                continue;
            }
            if splice.is_some() || old.id != new.id || old.page_settings != new.page_settings {
                return None;
            }
            let start = old
                .blocks
                .iter()
                .zip(&new.blocks)
                .take_while(|(left, right)| left == right)
                .count();
            let suffix = old.blocks[start..]
                .iter()
                .rev()
                .zip(new.blocks[start..].iter().rev())
                .take_while(|(left, right)| left == right)
                .count();
            let removed_ids = old.blocks[start..old.blocks.len() - suffix]
                .iter()
                .map(|block| match block {
                    Block::Paragraph(paragraph) => Some(paragraph.id.as_str().to_owned()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            let inserted = new.blocks[start..new.blocks.len() - suffix]
                .iter()
                .map(|block| match block {
                    Block::Paragraph(paragraph) => Some(ParagraphDtoV1::from(paragraph)),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            splice = Some(ParagraphSplice {
                section_index,
                section_id: old.id.as_str().to_owned(),
                start,
                removed_ids,
                inserted,
            });
        }
        let splice = splice?;
        let reconstructed =
            Self::apply_paragraph_splice(before, splice.clone(), after.revision).ok()?;
        (reconstructed == *after).then_some(splice)
    }

    fn apply_paragraph_splice(
        before: &WriterDocument,
        splice: ParagraphSplice,
        revision: u64,
    ) -> Result<WriterDocument, JournalError> {
        let mut candidate = before.clone();
        let section = candidate
            .sections
            .get_mut(splice.section_index)
            .ok_or(JournalError::InvalidFormat)?;
        if section.id.as_str() != splice.section_id
            || (splice.removed_ids.is_empty() && splice.inserted.is_empty())
        {
            return Err(JournalError::InvalidFormat);
        }
        let end = splice
            .start
            .checked_add(splice.removed_ids.len())
            .ok_or(JournalError::InvalidFormat)?;
        let removed = section
            .blocks
            .get(splice.start..end)
            .ok_or(JournalError::InvalidFormat)?;
        for (block, id) in removed.iter().zip(&splice.removed_ids) {
            if !matches!(block, Block::Paragraph(paragraph) if paragraph.id.as_str() == id) {
                return Err(JournalError::InvalidFormat);
            }
        }
        let replacement = splice
            .inserted
            .into_iter()
            .map(|dto| Block::Paragraph(dto.into()));
        drop(section.blocks.splice(splice.start..end, replacement));
        candidate.revision = revision;
        Ok(candidate)
    }

    fn apply_paragraph_delta(
        before: &WriterDocument,
        delta: ParagraphDelta,
        revision: u64,
    ) -> Result<WriterDocument, JournalError> {
        let mut candidate = before.clone();
        let block = candidate
            .sections
            .get_mut(delta.section_index)
            .and_then(|section| section.blocks.get_mut(delta.block_index))
            .ok_or(JournalError::InvalidFormat)?;
        let Block::Paragraph(old) = block else {
            return Err(JournalError::InvalidFormat);
        };
        let replacement: Paragraph = delta.paragraph.into();
        if old.id != replacement.id {
            return Err(JournalError::InvalidFormat);
        }
        *old = replacement;
        candidate.revision = revision;
        Ok(candidate)
    }

    fn validate_package(document: &WriterDocument) -> Result<(), JournalError> {
        let bytes = TkoPackageService::serialize(document, env!("CARGO_PKG_VERSION"))
            .map_err(|_| JournalError::InvalidFormat)?;
        if Self::decode_package(&bytes)? != *document {
            return Err(JournalError::InvalidFormat);
        }
        Ok(())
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
            .as_chunks::<2>()
            .0
            .iter()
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
        InMemoryWriterDocumentRepository, SequentialWriterIdTool, TextPosition, WriterCommand,
        WriterEditorService,
    };

    #[test]
    fn actual_writer_revisions_round_trip_with_generated_ids_and_undo() {
        let mut editor = WriterEditorService::new(
            InMemoryWriterDocumentRepository::new(),
            SequentialWriterIdTool::new(),
        );
        let initial = editor.create_document("Journal test");
        let checkpoint = TkoPackageService::serialize(&initial, "test").expect("checkpoint");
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
        WriterRecoveryJournalService::append_revision(&mut journal, &checkpoint, &initial, &edited)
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
        WriterRecoveryJournalService::append_revision(&mut journal, &checkpoint, &edited, &split)
            .expect("record split");
        let undone = editor.undo(&split.id).expect("undo");
        let head = WriterRecoveryJournalService::append_revision(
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
    fn publication_verification_rejects_different_checkpoint_and_valid_alternate_chain() {
        let mut editor = WriterEditorService::new(
            InMemoryWriterDocumentRepository::new(),
            SequentialWriterIdTool::new(),
        );
        let initial = editor.create_document("Publication test");
        let root = std::env::temp_dir().join(format!(
            "turkuaz-writer-publication-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let mut live = LiveWriterJournal::begin_persistent(&initial, &root).expect("begin");
        let mut edited = initial.clone();
        edited.title = "First edit".to_owned();
        edited.revision += 1;
        live.record(&initial, &edited).expect("publish");
        let head = live.head();
        assert_eq!(
            LiveWriterJournal::reopen_generation(&root, &head),
            Ok(edited.clone())
        );

        let mut alternate = edited.clone();
        alternate.title = "Different edit".to_owned();
        let mut other =
            WriterRecoveryJournalService::from_checkpoint(&live.checkpoint).expect("anchor");
        WriterRecoveryJournalService::append_revision(
            &mut other,
            &live.checkpoint,
            &initial,
            &alternate,
        )
        .expect("alternate chain");
        assert_eq!(other.head_revision(), head.revision);
        assert_eq!(
            LiveWriterJournal::verify_published_generation(&root, &live.checkpoint, &other),
            Err(JournalError::InvalidFormat)
        );

        let mut wrong = initial.clone();
        wrong.title = "Wrong checkpoint".to_owned();
        let bytes = TkoPackageService::serialize(&wrong, "test").expect("wrong checkpoint");
        let path = root.join(RECOVERY_JOURNAL_CHECKPOINT_FILE);
        std::fs::write(&path, bytes).expect("replace checkpoint");
        let mut next = edited.clone();
        next.title = "Second edit".to_owned();
        next.revision += 1;
        assert_eq!(
            live.record(&edited, &next),
            Err(JournalError::InvalidAnchor)
        );
        assert_eq!(live.head(), head);
        std::fs::write(path, &live.checkpoint).expect("restore checkpoint");
        assert_eq!(
            LiveWriterJournal::reopen_generation(&root, &head),
            Ok(edited)
        );
        drop(live);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn large_unchanged_paragraph_is_not_stored_in_small_edit_payload() {
        let mut editor = WriterEditorService::new(
            InMemoryWriterDocumentRepository::new(),
            SequentialWriterIdTool::new(),
        );
        let initial = editor.create_document("Large document");
        let Block::Paragraph(paragraph) = &initial.sections[0].blocks[0] else {
            panic!("paragraph expected");
        };
        let text = editor
            .execute(
                &initial.id,
                WriterCommand::InsertText {
                    position: TextPosition {
                        paragraph_id: paragraph.id.clone(),
                        run_id: paragraph.runs[0].id.clone(),
                        offset: 0,
                    },
                    text: "a".repeat(40_000),
                },
            )
            .expect("large text");
        let before = editor
            .execute_batch(
                &text.id,
                &[WriterCommand::SplitParagraphAtOffset {
                    paragraph_id: paragraph.id.clone(),
                    offset: 40_000,
                }],
            )
            .expect("split");
        let Block::Paragraph(last) = &before.sections[0].blocks[1] else {
            panic!("paragraph expected");
        };
        let after = editor
            .execute(
                &before.id,
                WriterCommand::InsertText {
                    position: TextPosition {
                        paragraph_id: last.id.clone(),
                        run_id: last.runs[0].id.clone(),
                        offset: 0,
                    },
                    text: "Türkçe 🙂".to_owned(),
                },
            )
            .expect("small edit");
        let checkpoint = TkoPackageService::serialize(&before, "test").expect("checkpoint");
        assert!(checkpoint.len() > MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES / 2);
        let mut journal =
            WriterRecoveryJournalService::from_checkpoint(&checkpoint).expect("journal");
        assert_eq!(
            WriterRecoveryJournalService::append_postimage(
                &mut journal,
                &checkpoint,
                &before,
                &after,
            ),
            Err(JournalError::LimitExceeded)
        );
        let head = WriterRecoveryJournalService::append_revision(
            &mut journal,
            &checkpoint,
            &before,
            &after,
        )
        .expect("delta");
        let payloads = journal.verified_payloads(&head).expect("payloads");
        assert!(
            payloads[0].1.starts_with(RECOVERY_JOURNAL_RUN_TEXT_PREFIX)
                || payloads[0].1.starts_with(RECOVERY_JOURNAL_PARAGRAPH_PREFIX)
        );
        assert!(payloads[0].1.len() < 2048);
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &checkpoint, &head),
            Ok(after.clone())
        );
        let mut wrong = after.clone();
        wrong.title = "Unrecorded title".to_owned();
        wrong.revision += 1;
        let original = journal.clone();
        assert_eq!(
            WriterRecoveryJournalService::append_revision(
                &mut journal,
                &checkpoint,
                &after,
                &wrong,
            ),
            Err(JournalError::LimitExceeded)
        );
        assert_eq!(journal, original);

        let Block::Paragraph(last) = &after.sections[0].blocks[1] else {
            panic!("paragraph expected");
        };
        let split = editor
            .execute_batch(
                &after.id,
                &[WriterCommand::SplitParagraphAtOffset {
                    paragraph_id: last.id.clone(),
                    offset: 3,
                }],
            )
            .expect("split short paragraph");
        let head = WriterRecoveryJournalService::append_revision(
            &mut journal,
            &checkpoint,
            &after,
            &split,
        )
        .expect("split splice");
        let records = journal.verified_payloads(&head).expect("records");
        let yaml = records[1]
            .1
            .strip_prefix(RECOVERY_JOURNAL_BLOCK_PREFIX)
            .expect("splice payload");
        assert!(records[1].1.len() < 4096);
        let mut invalid: ParagraphSplice =
            TkoYamlTool::deserialize(yaml.as_bytes()).expect("splice");
        invalid.removed_ids[0] = "wrong".to_owned();
        assert_eq!(
            WriterRecoveryJournalService::apply_paragraph_splice(&after, invalid, split.revision),
            Err(JournalError::InvalidFormat)
        );
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &checkpoint, &head),
            Ok(split.clone())
        );
        let Block::Paragraph(left) = &split.sections[0].blocks[1] else {
            panic!("paragraph expected");
        };
        let Block::Paragraph(right) = &split.sections[0].blocks[2] else {
            panic!("paragraph expected");
        };
        let merged = editor
            .execute(
                &split.id,
                WriterCommand::MergeParagraph {
                    first_paragraph_id: left.id.clone(),
                    second_paragraph_id: right.id.clone(),
                },
            )
            .expect("merge");
        let head = WriterRecoveryJournalService::append_revision(
            &mut journal,
            &checkpoint,
            &split,
            &merged,
        )
        .expect("merge splice");
        let records = journal.verified_payloads(&head).expect("records");
        assert!(records[2].1.starts_with(RECOVERY_JOURNAL_BLOCK_PREFIX));
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &checkpoint, &head),
            Ok(merged)
        );
    }

    #[test]
    fn run_text_delta_round_trips_large_unicode_run_and_rejects_invalid_boundaries() {
        let mut editor = WriterEditorService::new(
            InMemoryWriterDocumentRepository::new(),
            SequentialWriterIdTool::new(),
        );
        let initial = editor.create_document("Large run");
        let Block::Paragraph(paragraph) = &initial.sections[0].blocks[0] else {
            panic!("paragraph expected");
        };
        let before = editor
            .execute(
                &initial.id,
                WriterCommand::InsertText {
                    position: TextPosition {
                        paragraph_id: paragraph.id.clone(),
                        run_id: paragraph.runs[0].id.clone(),
                        offset: 0,
                    },
                    text: format!("🙂{}ç", "a".repeat(70_000)),
                },
            )
            .expect("large text");
        let checkpoint = TkoPackageService::serialize(&before, "test").expect("checkpoint");
        let mut journal =
            WriterRecoveryJournalService::from_checkpoint(&checkpoint).expect("journal");
        let mut after = before.clone();
        let Block::Paragraph(paragraph) = &mut after.sections[0].blocks[0] else {
            panic!("paragraph expected");
        };
        paragraph.runs[0].text.replace_range(4..5, "é👩‍💻");
        after.revision += 1;
        let head = WriterRecoveryJournalService::append_revision(
            &mut journal,
            &checkpoint,
            &before,
            &after,
        )
        .expect("run delta");
        let records = journal.verified_payloads(&head).expect("records");
        let yaml = records[0]
            .1
            .strip_prefix(RECOVERY_JOURNAL_RUN_TEXT_PREFIX)
            .expect("run payload");
        assert!(records[0].1.len() < 2048);
        let patch: RunTextDelta = TkoYamlTool::deserialize(yaml.as_bytes()).expect("decode patch");
        assert_eq!(patch.start_byte, 4);
        assert_eq!(patch.end_byte, 5);
        assert_eq!(patch.inserted, "é👩‍💻");
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &checkpoint, &head),
            Ok(after.clone())
        );
        let mut invalid = patch.clone();
        invalid.start_byte = 1;
        assert_eq!(
            WriterRecoveryJournalService::apply_run_text_delta(&before, invalid, after.revision),
            Err(JournalError::InvalidFormat)
        );
        let mut invalid = patch;
        invalid.run_id = "wrong".to_owned();
        assert_eq!(
            WriterRecoveryJournalService::apply_run_text_delta(&before, invalid, after.revision),
            Err(JournalError::InvalidFormat)
        );

        // Reverse replacement must also replay exactly.
        let mut restored = before.clone();
        restored.revision = after.revision + 1;
        let head = WriterRecoveryJournalService::append_revision(
            &mut journal,
            &checkpoint,
            &after,
            &restored,
        )
        .expect("reverse replacement");
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &checkpoint, &head),
            Ok(restored.clone())
        );
        let mut deleted = restored.clone();
        let Block::Paragraph(paragraph) = &mut deleted.sections[0].blocks[0] else {
            panic!("paragraph expected");
        };
        paragraph.runs[0].text.replace_range(0..4, "");
        deleted.revision += 1;
        let head = WriterRecoveryJournalService::append_revision(
            &mut journal,
            &checkpoint,
            &restored,
            &deleted,
        )
        .expect("delete emoji");
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &checkpoint, &head),
            Ok(deleted)
        );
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
        assert!(
            WriterRecoveryJournalService::append_postimage(
                &mut journal,
                &checkpoint,
                &initial,
                &next,
            )
            .is_err()
        );
        assert_eq!(journal, before);
        journal
            .append("not a package".to_owned())
            .expect("opaque record");
        assert_eq!(
            WriterRecoveryJournalService::replay(&journal, &checkpoint, &journal.head()),
            Err(JournalError::InvalidFormat)
        );
    }
}

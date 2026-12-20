// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/writer_desktop_service.rs
// # 📌 Amac: Desktop Writer requestlerini canonical Writer command, storage ve recovery servislerine cevirir
// # 📌 Modul - FileType: Service - Rust
// # Version: 0.13.3
// # Aciklama: Edit, local TKO Open/Save ve autosave recovery akislarini domain Controller uzerinden koordine eder
// Bagimli Oldugu Katman: Service -> Controller -> Service -> Repo -> Tool

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use turkuaz_office_format_adapters::DocxCompatibilityReport;
use turkuaz_office_writer::{
    CharacterStyle, CharacterStylePatch, InMemoryWriterDocumentRepository, NodeId,
    ParagraphStylePatch, SequentialWriterIdTool, StyledTextRun, TextAlignment, TextPosition,
    TextRange, WriterAsset, WriterCommand, WriterController, WriterDocumentView, WriterEditorError,
    WriterTemplateSummary,
};

use crate::config::constants::{
    ERROR_ASSET_NOT_FOUND, ERROR_DOCUMENT_REVISION_CONFLICT, ERROR_INVALID_OFFSET,
    ERROR_INVALID_REPLACE_BATCH, ERROR_PARAGRAPH_NOT_FOUND, MAX_WRITER_PASTE_PARAGRAPHS,
};
use crate::config::constants::{RECENT_FILES_METADATA_NAME, RECOVERY_JOURNAL_PREVIEW_ENV};
use crate::repositories::recent_files_repository::RecentFilesRepository;
use crate::services::recent_files_service::{RecentFileEntry, RecentFilesService};
use crate::services::startup_file_service::StartupFileService;
use crate::services::writer_docx_service::WriterDocxService;
use crate::services::writer_file_session_service::{
    WriterFileSessionService, WriterFileSessionStatus,
};
use crate::services::writer_pdf_service::WriterPdfService;
use crate::services::writer_recovery_journal_service::{
    DiscoveredJournal, JournalSegmentDiscovery, LiveWriterJournal,
};
use crate::services::writer_recovery_service::{
    RecoveryComparison, RecoverySnapshot, WriterRecoveryService,
};
use crate::services::writer_storage_service::WriterStorageService;
use crate::tools::app_state_path_tool::AppStatePathTool;
use crate::tools::recovery_journal_tool::{JournalError, JournalHead};
use crate::tools::recovery_path_tool::RecoveryPathTool;
use crate::tools::startup_arguments_tool::StartupArgumentsTool;
use crate::views::error_dto::DesktopErrorDto;

pub struct WriterReplaceBatchEntry {
    pub paragraph_id: String,
    pub start_offset: usize,
    pub end_offset: usize,
    pub runs: Vec<StyledTextRun>,
}

pub struct WriterDesktopService {
    controller: WriterController<InMemoryWriterDocumentRepository, SequentialWriterIdTool>,
    recovery_service: WriterRecoveryService,
    file_session_service: WriterFileSessionService,
    recent_files_service: RecentFilesService,
    startup_file_service: StartupFileService,
    recovery_journal_enabled: bool,
    persistent_journal_root: Option<PathBuf>,
    managed_journal_parent: Option<PathBuf>,
    journal_startup_error: Option<JournalError>,
    live_recovery_journal: Option<LiveWriterJournal>,
}

impl WriterDesktopService {
    pub fn new() -> Self {
        let state_root = AppStatePathTool::state_root();
        Self::compose(
            RecoveryPathTool::recovery_directory(),
            state_root.join(RECENT_FILES_METADATA_NAME),
            StartupFileService::from_arguments(StartupArgumentsTool::arguments()),
        )
        .with_runtime_recovery_journal(
            &state_root,
            std::env::var_os(RECOVERY_JOURNAL_PREVIEW_ENV).as_deref(),
        )
    }

    pub fn with_recovery_root(recovery_root: PathBuf) -> Self {
        let recent_metadata_path = recovery_root
            .parent()
            .unwrap_or(recovery_root.as_path())
            .join(RECENT_FILES_METADATA_NAME);
        Self::with_state_roots(recovery_root, recent_metadata_path)
    }

    pub fn with_state_roots(recovery_root: PathBuf, recent_metadata_path: PathBuf) -> Self {
        Self::compose(
            recovery_root,
            recent_metadata_path,
            StartupFileService::empty(),
        )
    }

    pub fn with_state_roots_and_startup_arguments<I>(
        recovery_root: PathBuf,
        recent_metadata_path: PathBuf,
        arguments: I,
    ) -> Self
    where
        I: IntoIterator<Item = String>,
    {
        Self::compose(
            recovery_root,
            recent_metadata_path,
            StartupFileService::from_arguments(arguments),
        )
    }

    fn compose(
        recovery_root: PathBuf,
        recent_metadata_path: PathBuf,
        startup_file_service: StartupFileService,
    ) -> Self {
        let repository = InMemoryWriterDocumentRepository::new();
        let id_tool = SequentialWriterIdTool::new();
        let editor_service = turkuaz_office_writer::WriterEditorService::new(repository, id_tool);
        Self {
            controller: WriterController::new(editor_service),
            recovery_service: WriterRecoveryService::new(recovery_root),
            file_session_service: WriterFileSessionService::new(),
            recent_files_service: RecentFilesService::new(RecentFilesRepository::new(
                recent_metadata_path,
            )),
            startup_file_service,
            recovery_journal_enabled: false,
            persistent_journal_root: None,
            managed_journal_parent: None,
            journal_startup_error: None,
            live_recovery_journal: None,
        }
    }

    // Runtime preview follows the same native editing and recovery picker
    // as normal Writer. Only an exact opt-in enables journal publication.
    pub fn with_runtime_recovery_journal(
        mut self,
        state_root: &Path,
        value: Option<&OsStr>,
    ) -> Self {
        if !RecoveryPathTool::journal_preview_enabled(value) {
            return self;
        }
        match RecoveryPathTool::prepare_journal_preview_root(state_root) {
            Ok(parent) => self.with_managed_recovery_journal(parent),
            Err(error) => {
                // Preserve normal editing and TKO autosave. Expose the
                // startup failure through the existing journal list IPC.
                self.journal_startup_error = Some(error);
                self
            }
        }
    }

    // Explicit opt-in for integration and acceptance tests. The normal
    // desktop constructor keeps the existing snapshot-only behavior.
    pub fn with_recovery_journal(mut self) -> Self {
        self.recovery_journal_enabled = true;
        self
    }

    // Acceptance-only: root must be a new directory under an existing
    // caller-owned parent. One segment per opt-in; no automatic reuse,
    // startup discovery or deletion of persistent recovery data.
    pub fn with_persistent_recovery_journal(mut self, root: PathBuf) -> Self {
        self.recovery_journal_enabled = true;
        self.persistent_journal_root = Some(root);
        self.managed_journal_parent = None;
        self
    }

    // Acceptance-only managed rotation, retaining every previous segment.
    pub fn with_managed_recovery_journal(mut self, parent: PathBuf) -> Self {
        self.recovery_journal_enabled = true;
        self.persistent_journal_root = None;
        self.managed_journal_parent = Some(parent);
        self
    }

    pub fn recovery_journal_head(&self) -> Option<JournalHead> {
        self.live_recovery_journal
            .as_ref()
            .map(LiveWriterJournal::head)
    }

    fn edit_with_recovery_journal(
        &mut self,
        document_id: &str,
        operation: impl FnOnce(
            &mut WriterController<InMemoryWriterDocumentRepository, SequentialWriterIdTool>,
        ) -> Result<WriterDocumentView, DesktopErrorDto>,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        if !self.recovery_journal_enabled {
            return operation(&mut self.controller);
        }
        let before = self.controller.snapshot(document_id);
        let view = operation(&mut self.controller)?;
        let Some(before) = before else {
            self.live_recovery_journal = None;
            return Ok(view);
        };
        let Some(after) = self.controller.snapshot(document_id) else {
            self.live_recovery_journal = None;
            return Ok(view);
        };
        if before == after {
            return Ok(view);
        }
        let continuing = self.live_recovery_journal.is_some();
        let journal = self.live_recovery_journal.take().or_else(|| {
            if let Some(parent) = &self.managed_journal_parent {
                LiveWriterJournal::begin_managed(&before, parent).ok()
            } else if let Some(root) = &self.persistent_journal_root {
                LiveWriterJournal::begin_persistent(&before, root).ok()
            } else {
                LiveWriterJournal::begin(&before).ok()
            }
        });
        self.live_recovery_journal =
            journal.and_then(|mut journal| match journal.record(&before, &after) {
                Ok(()) => Some(journal),
                Err(JournalError::LimitExceeded) if continuing => {
                    // Keep the old segment locked and intact until the same edit
                    // has been attempted in one fresh managed segment.
                    let parent = self.managed_journal_parent.as_ref()?;
                    let mut replacement = LiveWriterJournal::begin_managed(&before, parent).ok()?;
                    replacement.record(&before, &after).ok()?;
                    Some(replacement)
                }
                Err(_) => None,
            });
        // Unsupported or failed recording leaves the acknowledged edit intact.
        // Managed mode retries a capacity failure once, then falls back.
        // Explicit single-segment mode never reuses an existing directory.
        // Autosave retains the canonical fallback.
        Ok(view)
    }

    #[must_use]
    pub fn has_startup_file(&self) -> bool {
        self.startup_file_service.has_pending_file()
    }

    pub fn take_startup_file(&mut self) -> Option<String> {
        self.startup_file_service.take()
    }

    pub fn list_recent_files(&self) -> Result<Vec<RecentFileEntry>, DesktopErrorDto> {
        self.recent_files_service
            .list()
            .map_err(DesktopErrorDto::from)
    }

    pub fn record_recent_file(&self, path: &str) -> Result<Vec<RecentFileEntry>, DesktopErrorDto> {
        self.recent_files_service
            .record(path)
            .map_err(DesktopErrorDto::from)
    }

    /// Called only when the native event loop confirms application exit.
    pub fn release_application_lock(&mut self) -> Result<(), DesktopErrorDto> {
        self.file_session_service
            .release_current_lock()
            .map_err(DesktopErrorDto::from)
    }

    pub fn create_document(&mut self) -> WriterDocumentView {
        self.live_recovery_journal = None;
        self.file_session_service.reset_untracked();
        self.controller.create("")
    }

    pub fn list_templates(&self) -> Result<Vec<WriterTemplateSummary>, DesktopErrorDto> {
        self.controller
            .templates()
            .map_err(|error| DesktopErrorDto::from(WriterEditorError::Template(error)))
    }

    pub fn create_document_from_template(
        &mut self,
        template_id: &str,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.live_recovery_journal = None;
        self.file_session_service.reset_untracked();
        self.controller
            .create_from_template(template_id)
            .map_err(DesktopErrorDto::from)
    }

    pub fn import_docx(
        &mut self,
        path: &str,
    ) -> Result<(WriterDocumentView, DocxCompatibilityReport), DesktopErrorDto> {
        let imported = WriterDocxService::import(path).map_err(DesktopErrorDto::from)?;
        let compatibility = imported.compatibility;
        self.live_recovery_journal = None;
        let view = self.controller.load_external(imported.document);
        self.file_session_service.reset_untracked();
        Ok((view, compatibility))
    }

    pub fn export_docx(&self, document_id: &str, path: &str) -> Result<String, DesktopErrorDto> {
        let document = self
            .controller
            .snapshot(document_id)
            .ok_or_else(|| DesktopErrorDto::from(WriterEditorError::DocumentNotFound))?;
        WriterDocxService::export(&document, path).map_err(DesktopErrorDto::from)
    }

    pub fn export_pdf(&self, document_id: &str, path: &str) -> Result<String, DesktopErrorDto> {
        let document = self
            .controller
            .snapshot(document_id)
            .ok_or_else(|| DesktopErrorDto::from(WriterEditorError::DocumentNotFound))?;
        WriterPdfService::new()
            .export(&document, path)
            .map_err(DesktopErrorDto::from)
    }

    pub fn open_document(&mut self, path: &str) -> Result<WriterDocumentView, DesktopErrorDto> {
        let resolved_path =
            WriterStorageService::resolve_open_path(path).map_err(DesktopErrorDto::from)?;
        let document = WriterStorageService::open(path).map_err(DesktopErrorDto::from)?;
        self.live_recovery_journal = None;
        let view = self.controller.load(document);
        self.file_session_service
            .track_open(&view.id, &resolved_path)
            .map_err(DesktopErrorDto::from)?;
        Ok(view)
    }

    pub fn save_document(
        &mut self,
        document_id: &str,
        path: &str,
    ) -> Result<(WriterDocumentView, String), DesktopErrorDto> {
        let document = self
            .controller
            .snapshot(document_id)
            .ok_or_else(|| DesktopErrorDto::from(WriterEditorError::DocumentNotFound))?;
        let target_path =
            WriterStorageService::resolve_save_path(path).map_err(DesktopErrorDto::from)?;
        let prepared = self
            .file_session_service
            .prepare_save(document_id, &target_path)
            .map_err(DesktopErrorDto::from)?;
        let saved_path =
            match WriterStorageService::save(&document, target_path.to_string_lossy().as_ref()) {
                Ok(value) => value,
                Err(error) => {
                    self.file_session_service.cancel_save(prepared);
                    return Err(DesktopErrorDto::from(error));
                }
            };
        self.file_session_service
            .commit_save(document_id, prepared)
            .map_err(DesktopErrorDto::from)?;
        if let Some(journal) = self.live_recovery_journal.take() {
            // Only a successful Save can suppress an exact journal head.
            // Failure leaves the candidate visible; never fail the saved document.
            let _ = journal.mark_saved(&document);
        }
        let _ = self.recovery_service.clear_document(document_id);
        Ok((WriterDocumentView::from(document), saved_path))
    }

    pub fn file_session_status(
        &self,
        document_id: &str,
    ) -> Result<WriterFileSessionStatus, DesktopErrorDto> {
        self.file_session_service
            .status(document_id)
            .map_err(DesktopErrorDto::from)
    }

    pub fn acknowledge_external_change(
        &mut self,
        document_id: &str,
    ) -> Result<WriterFileSessionStatus, DesktopErrorDto> {
        self.file_session_service
            .acknowledge_external_change(document_id)
            .map_err(DesktopErrorDto::from)
    }

    pub fn reload_from_disk(
        &mut self,
        document_id: &str,
    ) -> Result<(WriterDocumentView, WriterFileSessionStatus), DesktopErrorDto> {
        let path = self
            .file_session_service
            .current_path(document_id)
            .ok_or_else(|| DesktopErrorDto::from(crate::services::writer_file_session_service::WriterFileSessionError::InvalidPath))?;
        let document = WriterStorageService::open(path.to_string_lossy().as_ref())
            .map_err(DesktopErrorDto::from)?;
        self.live_recovery_journal = None;
        let view = self.controller.load(document);
        self.file_session_service
            .refresh_baseline(&view.id)
            .map_err(DesktopErrorDto::from)?;
        let status = self
            .file_session_service
            .status(&view.id)
            .map_err(DesktopErrorDto::from)?;
        Ok((view, status))
    }

    pub fn create_recovery_snapshot(
        &self,
        document_id: &str,
        source_path: Option<&str>,
        persisted_revision: u64,
    ) -> Result<RecoverySnapshot, DesktopErrorDto> {
        self.create_recovery_snapshot_with_journal_status(
            document_id,
            source_path,
            persisted_revision,
        )
        .map(|(snapshot, _)| snapshot)
    }

    // Ordinary snapshot success does not prove preview journal coverage.
    pub fn create_recovery_snapshot_with_journal_status(
        &self,
        document_id: &str,
        source_path: Option<&str>,
        persisted_revision: u64,
    ) -> Result<(RecoverySnapshot, bool), DesktopErrorDto> {
        let document = self
            .controller
            .snapshot(document_id)
            .ok_or_else(|| DesktopErrorDto::from(WriterEditorError::DocumentNotFound))?;
        let verified = self
            .live_recovery_journal
            .as_ref()
            .and_then(|journal| journal.verified_document().ok())
            .filter(|replayed| replayed == &document);
        let journal_degraded = self.journal_startup_error.is_some()
            || (self.managed_journal_parent.is_some() && verified.is_none());
        self.recovery_service
            .create_snapshot(
                verified.as_ref().unwrap_or(&document),
                source_path,
                persisted_revision,
            )
            .map(|snapshot| (snapshot, journal_degraded))
            .map_err(DesktopErrorDto::from)
    }

    // Native acceptance boundary for a future recovery picker. Listing
    // does not load a document or create an ordinary recovery snapshot.
    pub fn list_managed_journal_segments(
        &self,
    ) -> Result<Vec<JournalSegmentDiscovery>, DesktopErrorDto> {
        if let Some(error) = self.journal_startup_error {
            return Err(DesktopErrorDto::from(error));
        }
        let Some(parent) = &self.managed_journal_parent else {
            return Ok(Vec::new());
        };
        let mut segments =
            LiveWriterJournal::discover_segments(parent).map_err(DesktopErrorDto::from)?;
        segments.retain(|segment| {
            segment
                .root
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|id| LiveWriterJournal::managed_segment_path(parent, id).is_ok())
        });
        Ok(segments)
    }

    // Explicit selection creates an ordinary, untracked recovery copy.
    // The existing compare/restore flow can then open it with user consent.
    // Neither the current editor nor the original journal is modified.
    pub fn prepare_journal_recovery(
        &self,
        segment_id: &str,
        expected: &DiscoveredJournal,
    ) -> Result<RecoverySnapshot, DesktopErrorDto> {
        let parent = self
            .managed_journal_parent
            .as_ref()
            .ok_or_else(|| DesktopErrorDto::from(JournalError::InvalidFormat))?;
        let root = LiveWriterJournal::managed_segment_path(parent, segment_id)
            .map_err(DesktopErrorDto::from)?;
        let document =
            LiveWriterJournal::recover_selected(&root, expected).map_err(DesktopErrorDto::from)?;
        // A journal checkpoint is not proof of a saved source revision.
        self.recovery_service
            .create_snapshot(&document, None, 0)
            .map_err(DesktopErrorDto::from)
    }

    pub fn list_recovery_snapshots(&self) -> Result<Vec<RecoverySnapshot>, DesktopErrorDto> {
        self.recovery_service
            .list_snapshots()
            .map_err(DesktopErrorDto::from)
    }

    pub fn restore_recovery_snapshot(
        &mut self,
        snapshot_id: &str,
    ) -> Result<(WriterDocumentView, RecoverySnapshot), DesktopErrorDto> {
        let restored = self
            .recovery_service
            .restore(snapshot_id)
            .map_err(DesktopErrorDto::from)?;
        self.live_recovery_journal = None;
        let view = self.controller.load(restored.document);
        if let Some(source_path) = restored.snapshot.source_path.as_deref() {
            if let Ok(path) = WriterStorageService::resolve_open_path(source_path) {
                let _ = self.file_session_service.track_open(&view.id, &path);
            }
        } else {
            self.file_session_service.reset_untracked();
        }
        Ok((view, restored.snapshot))
    }

    pub fn compare_recovery_snapshot(
        &self,
        snapshot_id: &str,
    ) -> Result<RecoveryComparison, DesktopErrorDto> {
        self.recovery_service
            .compare(snapshot_id)
            .map_err(DesktopErrorDto::from)
    }

    pub fn discard_recovery_snapshot(&self, snapshot_id: &str) -> Result<(), DesktopErrorDto> {
        self.recovery_service
            .discard(snapshot_id)
            .map_err(DesktopErrorDto::from)
    }

    pub fn clear_recovery_for_document(&self, document_id: &str) -> Result<(), DesktopErrorDto> {
        self.recovery_service
            .clear_document(document_id)
            .map_err(DesktopErrorDto::from)
    }

    pub fn replace_paragraph_text(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        text: &str,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.replace_paragraph_text_with_style(document_id, paragraph_id, text, None)
    }

    pub fn replace_paragraph_text_with_style(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        text: &str,
        typing_style: Option<CharacterStyle>,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.replace_paragraph_text_with_typing_group(
            document_id,
            paragraph_id,
            text,
            typing_style,
            None,
        )
    }

    pub fn replace_paragraph_text_with_typing_group(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        text: &str,
        typing_style: Option<CharacterStyle>,
        typing_group: Option<&str>,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        let current = self.document(document_id)?;
        let paragraph = current
            .paragraphs
            .iter()
            .find(|item| item.id == paragraph_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;

        let commands = Self::paragraph_text_commands(paragraph, text, typing_style)?;
        if commands.is_empty() {
            return Ok(current);
        }

        let scoped_group = typing_group
            .filter(|group| !group.is_empty() && group.len() <= 64)
            .map(|group| format!("{paragraph_id}:{group}"));
        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute_batch_with_typing_group(document_id, &commands, scoped_group.as_deref())
                .map_err(DesktopErrorDto::from)
        })
    }

    fn paragraph_text_commands(
        paragraph: &turkuaz_office_writer::WriterParagraphView,
        text: &str,
        typing_style: Option<CharacterStyle>,
    ) -> Result<Vec<WriterCommand>, DesktopErrorDto> {
        let old_chars: Vec<char> = paragraph.plain_text.chars().collect();
        let new_chars: Vec<char> = text.chars().collect();
        let prefix = Self::common_prefix_length(&old_chars, &new_chars);
        let suffix = Self::common_suffix_length(&old_chars, &new_chars, prefix);
        let old_change_end = old_chars.len().saturating_sub(suffix);
        let new_change_end = new_chars.len().saturating_sub(suffix);
        let mut commands = Vec::new();

        if old_change_end > prefix {
            commands.push(WriterCommand::DeleteRange {
                range: TextRange {
                    anchor: Self::position_at_offset(paragraph, prefix)?,
                    focus: Self::position_at_offset(paragraph, old_change_end)?,
                },
            });
        }

        if new_change_end > prefix {
            let inserted: String = new_chars[prefix..new_change_end].iter().collect();
            let position = Self::position_at_offset(paragraph, prefix)?;
            commands.push(match typing_style.clone() {
                Some(style) => WriterCommand::InsertStyledText {
                    position,
                    text: inserted,
                    style,
                },
                None => WriterCommand::InsertText {
                    position,
                    text: inserted,
                },
            });
        }

        Ok(commands)
    }

    pub fn get_asset(
        &self,
        document_id: &str,
        asset_id: &str,
    ) -> Result<WriterAsset, DesktopErrorDto> {
        let document = self
            .controller
            .snapshot(document_id)
            .ok_or_else(|| DesktopErrorDto::from(WriterEditorError::DocumentNotFound))?;
        document
            .assets
            .into_iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_ASSET_NOT_FOUND))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_image_data(
        &mut self,
        document_id: &str,
        after_paragraph_id: &str,
        media_type: &str,
        data: Vec<u8>,
        alt_text: &str,
        width_twips: Option<u32>,
        height_twips: Option<u32>,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute(
                    document_id,
                    WriterCommand::InsertImageData {
                        after_paragraph_id: NodeId::new(after_paragraph_id),
                        media_type: media_type.to_owned(),
                        data,
                        alt_text: alt_text.to_owned(),
                        width_twips,
                        height_twips,
                    },
                )
                .map_err(DesktopErrorDto::from)
        })
    }

    pub fn replace_range_with_styled_runs(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        start_offset: usize,
        end_offset: usize,
        runs: Vec<StyledTextRun>,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.replace_range_with_styled_runs_checked(
            document_id,
            paragraph_id,
            start_offset,
            end_offset,
            runs,
            None,
        )
    }

    pub fn replace_range_with_styled_runs_checked(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        start_offset: usize,
        end_offset: usize,
        runs: Vec<StyledTextRun>,
        expected_revision: Option<u64>,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        let current = self.document(document_id)?;
        if expected_revision.is_some_and(|expected| current.revision != expected) {
            return Err(DesktopErrorDto::new(ERROR_DOCUMENT_REVISION_CONFLICT));
        }
        let paragraph = current
            .paragraphs
            .iter()
            .find(|item| item.id == paragraph_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;
        let start = start_offset.min(end_offset);
        let end = start_offset.max(end_offset);

        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute(
                    document_id,
                    WriterCommand::ReplaceRangeWithStyledRuns {
                        range: TextRange {
                            anchor: Self::position_at_offset(paragraph, start)?,
                            focus: Self::position_at_offset(paragraph, end)?,
                        },
                        runs,
                    },
                )
                .map_err(DesktopErrorDto::from)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn delete_cross_paragraph_range_checked(
        &mut self,
        document_id: &str,
        start_paragraph_id: &str,
        start_offset: usize,
        end_paragraph_id: &str,
        end_offset: usize,
        expected_revision: u64,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.replace_cross_paragraph_range_checked(
            document_id,
            start_paragraph_id,
            start_offset,
            end_paragraph_id,
            end_offset,
            Vec::new(),
            expected_revision,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn replace_cross_paragraph_range_checked(
        &mut self,
        document_id: &str,
        start_paragraph_id: &str,
        start_offset: usize,
        end_paragraph_id: &str,
        end_offset: usize,
        runs: Vec<StyledTextRun>,
        expected_revision: u64,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        let current = self.document(document_id)?;
        if current.revision != expected_revision {
            return Err(DesktopErrorDto::new(ERROR_DOCUMENT_REVISION_CONFLICT));
        }
        let start = current
            .paragraphs
            .iter()
            .position(|item| item.id == start_paragraph_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;
        let end = current
            .paragraphs
            .iter()
            .position(|item| item.id == end_paragraph_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;
        if start >= end {
            return Err(DesktopErrorDto::new(ERROR_INVALID_OFFSET));
        }
        let range = TextRange {
            anchor: Self::position_at_offset(&current.paragraphs[start], start_offset)?,
            focus: Self::position_at_offset(&current.paragraphs[end], end_offset)?,
        };
        // DeleteRange preserves the start run ID and the start offset.
        // The following insertion therefore targets the surviving anchor.
        let insertion = TextRange {
            anchor: range.anchor.clone(),
            focus: range.anchor.clone(),
        };
        let (flattened, offsets) = Self::flatten_paragraph_runs(runs, start_offset)?;
        let mut commands = vec![WriterCommand::DeleteRange { range }];
        if !flattened.is_empty() {
            commands.push(WriterCommand::ReplaceRangeWithStyledRuns {
                range: insertion,
                runs: flattened,
            });
        }
        Self::append_paragraph_splits(&mut commands, start_paragraph_id, offsets);
        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute_batch(document_id, &commands)
                .map_err(DesktopErrorDto::from)
        })
    }

    pub fn replace_range_with_paragraphs_checked(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        start_offset: usize,
        end_offset: usize,
        runs: Vec<StyledTextRun>,
        expected_revision: Option<u64>,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        let current = self.document(document_id)?;
        if expected_revision.is_some_and(|expected| current.revision != expected) {
            return Err(DesktopErrorDto::new(ERROR_DOCUMENT_REVISION_CONFLICT));
        }
        let paragraph = current
            .paragraphs
            .iter()
            .find(|item| item.id == paragraph_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;
        if start_offset > end_offset {
            return Err(DesktopErrorDto::new(ERROR_INVALID_OFFSET));
        }
        let range = TextRange {
            anchor: Self::position_at_offset(paragraph, start_offset)?,
            focus: Self::position_at_offset(paragraph, end_offset)?,
        };
        let (flattened, offsets) = Self::flatten_paragraph_runs(runs, start_offset)?;
        if offsets.is_empty() {
            return self.replace_range_with_styled_runs_checked(
                document_id,
                paragraph_id,
                start_offset,
                end_offset,
                flattened,
                expected_revision,
            );
        }
        let mut commands = Vec::new();
        if start_offset != end_offset || !flattened.is_empty() {
            commands.push(WriterCommand::ReplaceRangeWithStyledRuns {
                range,
                runs: flattened,
            });
        }
        Self::append_paragraph_splits(&mut commands, paragraph_id, offsets);
        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute_batch(document_id, &commands)
                .map_err(DesktopErrorDto::from)
        })
    }

    fn flatten_paragraph_runs(
        runs: Vec<StyledTextRun>,
        start_offset: usize,
    ) -> Result<(Vec<StyledTextRun>, Vec<usize>), DesktopErrorDto> {
        let mut flattened = Vec::new();
        let mut offsets = Vec::new();
        let mut offset = start_offset;
        for run in runs {
            for (index, part) in run.text.split('\n').enumerate() {
                if index > 0 {
                    if offsets.len() >= MAX_WRITER_PASTE_PARAGRAPHS - 1 {
                        return Err(DesktopErrorDto::new(ERROR_INVALID_REPLACE_BATCH));
                    }
                    offsets.push(offset);
                }
                if !part.is_empty() {
                    offset = offset.saturating_add(part.chars().count());
                    flattened.push(StyledTextRun {
                        text: part.to_owned(),
                        style: run.style.clone(),
                    });
                }
            }
        }
        Ok((flattened, offsets))
    }

    fn append_paragraph_splits(
        commands: &mut Vec<WriterCommand>,
        paragraph_id: &str,
        offsets: Vec<usize>,
    ) {
        // Split right-to-left against the original paragraph ID. Equal
        // offsets intentionally produce empty paragraphs.
        for offset in offsets.into_iter().rev() {
            commands.push(WriterCommand::SplitParagraphAtOffset {
                paragraph_id: NodeId::new(paragraph_id),
                offset,
            });
        }
    }

    pub fn replace_all_ranges_checked(
        &mut self,
        document_id: &str,
        expected_revision: u64,
        replacements: Vec<WriterReplaceBatchEntry>,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        // Reuse native file-lock and revision guards. Validate ALL ranges before
        // invoking the domain's all-or-nothing execute_batch/one-step history.
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        let current = self.document(document_id)?;
        if current.revision != expected_revision {
            return Err(DesktopErrorDto::new(ERROR_DOCUMENT_REVISION_CONFLICT));
        }
        if replacements.is_empty() || replacements.len() > 1000 {
            return Err(DesktopErrorDto::new(ERROR_INVALID_REPLACE_BATCH));
        }

        let mut previous: Option<(usize, usize)> = None;
        let mut commands = Vec::with_capacity(replacements.len());
        for replacement in replacements {
            let paragraph_index = current
                .paragraphs
                .iter()
                .position(|item| item.id == replacement.paragraph_id)
                .ok_or_else(|| DesktopErrorDto::new(ERROR_INVALID_REPLACE_BATCH))?;
            let paragraph = &current.paragraphs[paragraph_index];
            if replacement.start_offset >= replacement.end_offset
                || replacement.end_offset > paragraph.plain_text.chars().count()
                || replacement.runs.len() > 64
                || replacement
                    .runs
                    .iter()
                    .any(|run| run.text.contains('\n') || run.text.contains('\r'))
                || replacement
                    .runs
                    .iter()
                    .map(|run| run.text.chars().count())
                    .sum::<usize>()
                    > 4096
                || previous.is_some_and(|(prior_index, prior_start)| {
                    paragraph_index > prior_index
                        || (paragraph_index == prior_index && replacement.end_offset > prior_start)
                })
            {
                return Err(DesktopErrorDto::new(ERROR_INVALID_REPLACE_BATCH));
            }
            previous = Some((paragraph_index, replacement.start_offset));
            commands.push(WriterCommand::ReplaceRangeWithStyledRuns {
                range: TextRange {
                    anchor: Self::position_at_offset(paragraph, replacement.start_offset)?,
                    focus: Self::position_at_offset(paragraph, replacement.end_offset)?,
                },
                runs: replacement.runs,
            });
        }

        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute_batch(document_id, &commands)
                .map_err(DesktopErrorDto::from)
        })
    }

    pub fn apply_character_style(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        start_offset: usize,
        end_offset: usize,
        patch: CharacterStylePatch,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        let current = self.document(document_id)?;
        let paragraph = current
            .paragraphs
            .iter()
            .find(|item| item.id == paragraph_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;
        let start = start_offset.min(end_offset);
        let end = start_offset.max(end_offset);

        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute(
                    document_id,
                    WriterCommand::ApplyCharacterStyle {
                        range: TextRange {
                            anchor: Self::position_at_offset(paragraph, start)?,
                            focus: Self::position_at_offset(paragraph, end)?,
                        },
                        patch,
                    },
                )
                .map_err(DesktopErrorDto::from)
        })
    }

    pub fn apply_paragraph_alignment(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        alignment: TextAlignment,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute(
                    document_id,
                    WriterCommand::ApplyParagraphStyle {
                        paragraph_id: NodeId::new(paragraph_id),
                        patch: ParagraphStylePatch {
                            alignment: Some(alignment),
                        },
                    },
                )
                .map_err(DesktopErrorDto::from)
        })
    }

    pub fn split_paragraph(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        offset: usize,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        let current = self.document(document_id)?;
        let paragraph = current
            .paragraphs
            .iter()
            .find(|item| item.id == paragraph_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;
        let position = Self::position_at_offset(paragraph, offset)?;

        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute(document_id, WriterCommand::SplitParagraph { position })
                .map_err(DesktopErrorDto::from)
        })
    }

    pub fn replace_and_split_paragraph(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
        text: &str,
        offset: usize,
        typing_style: Option<CharacterStyle>,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        let current = self.document(document_id)?;
        let paragraph = current
            .paragraphs
            .iter()
            .find(|item| item.id == paragraph_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;
        if offset > text.chars().count() {
            return Err(DesktopErrorDto::new(ERROR_INVALID_OFFSET));
        }
        let mut commands = Self::paragraph_text_commands(paragraph, text, typing_style)?;
        commands.push(WriterCommand::SplitParagraphAtOffset {
            paragraph_id: NodeId::new(paragraph_id),
            offset,
        });
        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute_batch(document_id, &commands)
                .map_err(DesktopErrorDto::from)
        })
    }

    pub fn merge_with_previous(
        &mut self,
        document_id: &str,
        paragraph_id: &str,
    ) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        let current = self.document(document_id)?;
        let paragraph_index = current
            .paragraphs
            .iter()
            .position(|item| item.id == paragraph_id)
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;
        let previous = paragraph_index
            .checked_sub(1)
            .and_then(|index| current.paragraphs.get(index))
            .ok_or_else(|| DesktopErrorDto::new(ERROR_PARAGRAPH_NOT_FOUND))?;

        self.edit_with_recovery_journal(document_id, |controller| {
            controller
                .execute(
                    document_id,
                    WriterCommand::MergeParagraph {
                        first_paragraph_id: NodeId::new(&previous.id),
                        second_paragraph_id: NodeId::new(paragraph_id),
                    },
                )
                .map_err(DesktopErrorDto::from)
        })
    }

    pub fn undo(&mut self, document_id: &str) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        self.edit_with_recovery_journal(document_id, |controller| {
            controller.undo(document_id).map_err(DesktopErrorDto::from)
        })
    }

    pub fn redo(&mut self, document_id: &str) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.file_session_service
            .ensure_writable(document_id)
            .map_err(DesktopErrorDto::from)?;
        self.edit_with_recovery_journal(document_id, |controller| {
            controller.redo(document_id).map_err(DesktopErrorDto::from)
        })
    }

    fn document(&self, document_id: &str) -> Result<WriterDocumentView, DesktopErrorDto> {
        self.controller
            .get(document_id)
            .ok_or_else(|| DesktopErrorDto::from(WriterEditorError::DocumentNotFound))
    }

    fn common_prefix_length(left: &[char], right: &[char]) -> usize {
        left.iter()
            .zip(right.iter())
            .take_while(|(left_char, right_char)| left_char == right_char)
            .count()
    }

    fn common_suffix_length(left: &[char], right: &[char], prefix: usize) -> usize {
        let left_remaining = left.len().saturating_sub(prefix);
        let right_remaining = right.len().saturating_sub(prefix);
        left.iter()
            .rev()
            .take(left_remaining)
            .zip(right.iter().rev().take(right_remaining))
            .take_while(|(left_char, right_char)| left_char == right_char)
            .count()
    }

    fn position_at_offset(
        paragraph: &turkuaz_office_writer::WriterParagraphView,
        offset: usize,
    ) -> Result<TextPosition, DesktopErrorDto> {
        let paragraph_length = paragraph.plain_text.chars().count();
        if offset > paragraph_length {
            return Err(DesktopErrorDto::new(ERROR_INVALID_OFFSET));
        }

        let mut remaining = offset;
        for run in &paragraph.runs {
            let run_length = run.text.chars().count();
            if remaining <= run_length {
                return Ok(TextPosition {
                    paragraph_id: NodeId::new(&paragraph.id),
                    run_id: NodeId::new(&run.id),
                    offset: remaining,
                });
            }
            remaining -= run_length;
        }

        Err(DesktopErrorDto::new(ERROR_INVALID_OFFSET))
    }
}

impl Default for WriterDesktopService {
    fn default() -> Self {
        Self::new()
    }
}

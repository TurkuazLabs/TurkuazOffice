// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/sheet_desktop_service.rs
// # 📌 Amac: Desktop Sheet requestlerini canonical Sheet Controller akisina cevirir
// # 📌 Modul - FileType: Service - Rust
// Version: 0.11.0
// File lock lifecycle revision: P0.13.3 (shared module contract unchanged)
// Aciklama: Create/get/cell/formula/format/table/conditional-format/chart/range-summary/query/evaluated-cell/clear islemlerini domain Controller uzerinden koordine eder
// Bagimli Oldugu Katman: Service -> Controller -> Service -> Repo -> Tool

use std::collections::HashMap;
use std::path::PathBuf;

use turkuaz_office_sheet::{
    CellFormat, CellFormatView, CellValue, CellView, ChartDataView, ChartType,
    InMemorySheetDocumentRepository, SequentialSheetIdTool, SheetConditionalFormatCondition,
    SheetConditionalFormatMatchView, SheetConditionalFormatStyle, SheetController,
    SheetDocumentView, SheetError, SheetFilter, SheetRange, SheetRangeSummaryView,
    SheetRowQueryView, SheetService, SheetSort,
};

use crate::services::sheet_recovery_service::{
    SheetAutosaveReceipt, SheetRecoveryError, SheetRecoveryScan, SheetRecoveryService,
};
use crate::services::sheet_storage_service::{
    SheetSaveReceipt, SheetSavedFile, SheetStorageError, SheetStorageService,
};

use crate::tools::recovery_path_tool::RecoveryPathTool;

type DesktopSheetController =
    SheetController<InMemorySheetDocumentRepository, SequentialSheetIdTool>;

pub struct SheetDesktopService {
    controller: DesktopSheetController,
    saved_files: HashMap<String, SheetSavedFile>,
    recovery: SheetRecoveryService,
}

impl SheetDesktopService {
    pub fn new() -> Self {
        Self::with_recovery_root(RecoveryPathTool::sheet_recovery_directory())
    }

    pub fn with_recovery_root(recovery_root: PathBuf) -> Self {
        let service = SheetService::new(
            InMemorySheetDocumentRepository::new(),
            SequentialSheetIdTool::new(),
        );
        Self {
            controller: SheetController::new(service),
            saved_files: HashMap::new(),
            recovery: SheetRecoveryService::new(recovery_root),
        }
    }

    pub fn create_document(&mut self) -> SheetDocumentView {
        self.controller.create("")
    }

    /// Backend-only open with an owned lease; locked paths fail closed.
    pub fn open_document(
        &mut self,
        path: &str,
    ) -> Result<(SheetDocumentView, String), SheetStorageError> {
        let (bytes, mut session) = SheetStorageService::read_native(path)?;
        let view = self.controller.load_tko(&bytes)?;
        session.saved_revision = view.revision;
        let resolved_path = session.path.to_string_lossy().into_owned();
        self.saved_files.insert(view.id.clone(), session);
        Ok((view, resolved_path))
    }

    /// Caller-driven autosave tick. Only the canonical revision is captured.
    pub fn autosave_document(
        &mut self,
        document_id: &str,
        expected_revision: u64,
    ) -> Result<Option<SheetAutosaveReceipt>, SheetRecoveryError> {
        let document = self
            .controller
            .snapshot(document_id)
            .ok_or(SheetRecoveryError::DocumentNotFound)?;
        if document.revision != expected_revision {
            return Err(SheetRecoveryError::RevisionConflict);
        }
        let baseline = self.saved_files.get(document_id);
        let source = baseline.map(|file| file.path.to_string_lossy());
        self.recovery.snapshot(
            &document,
            source.as_deref(),
            baseline.map(|file| file.saved_revision),
        )
    }

    pub fn scan_recovery(&self) -> Result<SheetRecoveryScan, SheetRecoveryError> {
        self.recovery.scan()
    }

    pub fn restore_recovery(
        &mut self,
        snapshot_id: &str,
        expected_revision: u64,
    ) -> Result<SheetDocumentView, SheetRecoveryError> {
        let bytes = self
            .recovery
            .restore_bytes(snapshot_id, expected_revision)?;
        Ok(self.controller.load_tko(&bytes)?)
    }

    pub fn save_document(
        &mut self,
        document_id: &str,
        expected_revision: u64,
        path: &str,
    ) -> Result<SheetSaveReceipt, SheetStorageError> {
        self.persist_document(document_id, expected_revision, path, false)
    }

    /// Save to a new path; the active baseline changes only after publication succeeds.
    pub fn save_document_as(
        &mut self,
        document_id: &str,
        expected_revision: u64,
        path: &str,
    ) -> Result<SheetSaveReceipt, SheetStorageError> {
        self.persist_document(document_id, expected_revision, path, true)
    }

    fn persist_document(
        &mut self,
        document_id: &str,
        expected_revision: u64,
        path: &str,
        save_as: bool,
    ) -> Result<SheetSaveReceipt, SheetStorageError> {
        let document = self
            .controller
            .snapshot(document_id)
            .ok_or(SheetStorageError::DocumentNotFound)?;
        if document.revision != expected_revision {
            return Err(SheetStorageError::RevisionConflict);
        }
        let target = SheetStorageService::resolve_save_path(path)?;
        if let Some(session) = self.saved_files.get_mut(document_id) {
            if !save_as {
                let mut receipt = SheetStorageService::save_existing(&document, &target, session)?;
                receipt.recovery_cleared = self.recovery.clear_document(document_id);
                return Ok(receipt);
            }
            if session.path == target {
                return Err(SheetStorageError::SaveAsSamePath);
            }
        }
        let (saved, mut receipt) = SheetStorageService::save_new(&document, target)?;
        if let Some(mut previous) = self.saved_files.insert(document_id.to_owned(), saved) {
            receipt.previous_lock_released = previous.release().is_ok();
        }
        receipt.recovery_cleared = self.recovery.clear_document(document_id);
        Ok(receipt)
    }

    /// Native exit cleanup must attempt every owned lease, not stop at the
    /// first failed release, and must leave recovery snapshots untouched.
    pub fn release_application_locks(&mut self) -> Result<(), SheetStorageError> {
        let mut failure = None;
        for session in self.saved_files.values_mut() {
            if let Err(error) = session.release() {
                let _ = failure.get_or_insert(error);
            }
        }
        failure.map_or(Ok(()), Err)
    }

    pub fn close_document(
        &mut self,
        document_id: &str,
        expected_revision: u64,
        discard_unsaved: bool,
    ) -> Result<bool, SheetStorageError> {
        let document = self
            .controller
            .snapshot(document_id)
            .ok_or(SheetStorageError::DocumentNotFound)?;
        if document.revision != expected_revision {
            return Err(SheetStorageError::RevisionConflict);
        }
        if !discard_unsaved
            && !self
                .saved_files
                .get(document_id)
                .is_some_and(|session| session.saved_revision == document.revision)
        {
            return Err(SheetStorageError::UnsavedChanges);
        }
        if let Some(session) = self.saved_files.get_mut(document_id) {
            session.release()?;
        }
        self.saved_files.remove(document_id);
        self.controller.close(document_id);
        // A failed cleanup does not misreport the already completed close.
        Ok(self.recovery.clear_document(document_id))
    }

    pub fn get_document(&self, document_id: &str) -> Result<SheetDocumentView, SheetError> {
        self.controller
            .get(document_id)
            .ok_or(SheetError::DocumentNotFound)
    }

    pub fn history_availability(&self, document_id: &str) -> Result<(bool, bool), SheetError> {
        self.controller.history_availability(document_id)
    }

    pub fn undo(
        &mut self,
        document_id: &str,
        expected_revision: u64,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller.undo(document_id, expected_revision)
    }

    pub fn redo(
        &mut self,
        document_id: &str,
        expected_revision: u64,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller.redo(document_id, expected_revision)
    }

    pub fn set_text(
        &mut self,
        document_id: &str,
        worksheet_id: &str,
        reference: &str,
        value: &str,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller.set_cell_a1(
            document_id,
            worksheet_id,
            reference,
            CellValue::Text(value.to_owned()),
        )
    }

    pub fn set_number(
        &mut self,
        document_id: &str,
        worksheet_id: &str,
        reference: &str,
        value: f64,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller.set_cell_a1(
            document_id,
            worksheet_id,
            reference,
            CellValue::Number(value),
        )
    }

    pub fn set_boolean(
        &mut self,
        document_id: &str,
        worksheet_id: &str,
        reference: &str,
        value: bool,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller.set_cell_a1(
            document_id,
            worksheet_id,
            reference,
            CellValue::Boolean(value),
        )
    }

    pub fn set_formula(
        &mut self,
        document_id: &str,
        worksheet_id: &str,
        reference: &str,
        expression: &str,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller
            .set_formula_a1(document_id, worksheet_id, reference, expression)
    }

    pub fn cell_format(
        &self,
        document_id: &str,
        worksheet_id: &str,
        reference: &str,
    ) -> Result<CellFormatView, SheetError> {
        self.controller
            .cell_format_a1(document_id, worksheet_id, reference)
    }

    pub fn set_cell_format(
        &mut self,
        document_id: &str,
        worksheet_id: &str,
        reference: &str,
        format: CellFormat,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller
            .set_cell_format_a1(document_id, worksheet_id, reference, format)
    }

    pub fn create_table(
        &mut self,
        document_id: &str,
        worksheet_id: &str,
        range: SheetRange,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller
            .create_table(document_id, worksheet_id, range)
    }

    pub fn remove_table(
        &mut self,
        document_id: &str,
        table_id: &str,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller.remove_table(document_id, table_id)
    }

    pub fn create_conditional_format(
        &mut self,
        document_id: &str,
        worksheet_id: &str,
        range: SheetRange,
        condition: SheetConditionalFormatCondition,
        style: SheetConditionalFormatStyle,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller.create_conditional_format(
            document_id,
            worksheet_id,
            range,
            condition,
            style,
        )
    }

    pub fn remove_conditional_format(
        &mut self,
        document_id: &str,
        rule_id: &str,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller
            .remove_conditional_format(document_id, rule_id)
    }

    pub fn conditional_format_matches(
        &self,
        document_id: &str,
        worksheet_id: &str,
        range: SheetRange,
    ) -> Result<Vec<SheetConditionalFormatMatchView>, SheetError> {
        self.controller
            .conditional_format_matches(document_id, worksheet_id, range)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_chart(
        &mut self,
        document_id: &str,
        worksheet_id: &str,
        chart_type: ChartType,
        title: &str,
        start_row: u32,
        end_row: u32,
        category_column: u32,
        value_column: u32,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller.create_chart(
            document_id,
            worksheet_id,
            chart_type,
            title,
            start_row,
            end_row,
            category_column,
            value_column,
        )
    }

    pub fn remove_chart(
        &mut self,
        document_id: &str,
        chart_id: &str,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller.remove_chart(document_id, chart_id)
    }

    pub fn chart_data(
        &self,
        document_id: &str,
        chart_id: &str,
    ) -> Result<ChartDataView, SheetError> {
        self.controller.chart_data(document_id, chart_id)
    }

    pub fn range_summary(
        &self,
        document_id: &str,
        worksheet_id: &str,
        range: SheetRange,
    ) -> Result<SheetRangeSummaryView, SheetError> {
        self.controller
            .range_summary(document_id, worksheet_id, range)
    }

    pub fn query_rows(
        &self,
        document_id: &str,
        worksheet_id: &str,
        range: SheetRange,
        filter: Option<&SheetFilter>,
        sort: Option<SheetSort>,
    ) -> Result<SheetRowQueryView, SheetError> {
        self.controller
            .query_rows(document_id, worksheet_id, range, filter, sort)
    }

    pub fn evaluated_cell(
        &self,
        document_id: &str,
        worksheet_id: &str,
        reference: &str,
    ) -> Result<Option<CellView>, SheetError> {
        self.controller
            .evaluated_cell_a1(document_id, worksheet_id, reference)
    }

    pub fn clear_cell(
        &mut self,
        document_id: &str,
        worksheet_id: &str,
        reference: &str,
    ) -> Result<SheetDocumentView, SheetError> {
        self.controller
            .clear_cell_a1(document_id, worksheet_id, reference)
    }
}

impl Default for SheetDesktopService {
    fn default() -> Self {
        Self::new()
    }
}

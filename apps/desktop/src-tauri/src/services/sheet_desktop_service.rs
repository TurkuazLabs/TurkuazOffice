// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/sheet_desktop_service.rs
// # 📌 Amac: Desktop Sheet requestlerini canonical Sheet Controller akisina cevirir
// # 📌 Modul - FileType: Service - Rust
// Version: 0.11.0
// Aciklama: Create/get/cell/formula/format/table/conditional-format/chart/range-summary/query/evaluated-cell/clear islemlerini domain Controller uzerinden koordine eder
// Bagimli Oldugu Katman: Service -> Controller -> Service -> Repo -> Tool

use turkuaz_office_sheet::{
    CellFormat, CellFormatView, CellValue, CellView, ChartDataView, ChartType,
    InMemorySheetDocumentRepository, SequentialSheetIdTool, SheetConditionalFormatCondition,
    SheetConditionalFormatMatchView, SheetConditionalFormatStyle, SheetController,
    SheetDocumentView, SheetError, SheetFilter, SheetRange, SheetRangeSummaryView,
    SheetRowQueryView, SheetService, SheetSort,
};

use crate::services::sheet_storage_service::{SheetStorageError, SheetStorageService};

type DesktopSheetController =
    SheetController<InMemorySheetDocumentRepository, SequentialSheetIdTool>;

pub struct SheetDesktopService {
    controller: DesktopSheetController,
}

impl SheetDesktopService {
    pub fn new() -> Self {
        let service = SheetService::new(
            InMemorySheetDocumentRepository::new(),
            SequentialSheetIdTool::new(),
        );
        Self {
            controller: SheetController::new(service),
        }
    }

    pub fn create_document(&mut self) -> SheetDocumentView {
        self.controller.create("")
    }

    /// Backend-only open. UI dirty guard and file-session tracking are separate acceptance gates.
    pub fn open_document(
        &mut self,
        path: &str,
    ) -> Result<(SheetDocumentView, String), SheetStorageError> {
        let (bytes, resolved_path) = SheetStorageService::read_native(path)?;
        let view = self.controller.load_tko(&bytes)?;
        Ok((view, resolved_path))
    }

    pub fn get_document(&self, document_id: &str) -> Result<SheetDocumentView, SheetError> {
        self.controller
            .get(document_id)
            .ok_or(SheetError::DocumentNotFound)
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

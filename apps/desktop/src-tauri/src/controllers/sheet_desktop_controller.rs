// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/controllers/sheet_desktop_controller.rs
// # 📌 Amac: Tauri Sheet IPC requestlerini alip yalnizca SheetDesktopService cagirir
// # 📌 Modul - FileType: Controller - Rust
// Version: 0.11.0
// Aciklama: Sheet create/get/cell/formula/format/table/conditional-format/chart/range-summary/query/evaluated-cell/clear request ve state sinirini business logic tasimadan yonetir
// Bagimli Oldugu Katman: Controller -> Service

use std::sync::Mutex;

use tauri::State;

use crate::config::constants::ERROR_STATE_LOCK;
use crate::services::sheet_desktop_service::SheetDesktopService;
use crate::views::error_dto::DesktopErrorDto;
use crate::views::sheet_dto::{
    SheetCellDto, SheetCellFormatDto, SheetChartCreateRequestDto, SheetChartDataDto,
    SheetChartDataRequestDto, SheetChartRemoveRequestDto, SheetConditionalFormatCreateRequestDto,
    SheetConditionalFormatMatchDto, SheetConditionalFormatMatchesRequestDto,
    SheetConditionalFormatRemoveRequestDto, SheetDocumentDto, SheetRangeSummaryDto,
    SheetRangeSummaryRequestDto, SheetRowQueryRequestDto, SheetRowQueryResultDto,
    SheetTableCreateRequestDto, SheetTableRemoveRequestDto,
};

use crate::views::sheet_dto::{
    SheetAutosaveReceiptDto, SheetHistoryAvailabilityDto, SheetOpenDto, SheetRecoveryScanDto,
    SheetSaveReceiptDto,
};

pub type SheetDesktopState = Mutex<SheetDesktopService>;

#[tauri::command]
pub fn sheet_create_document(
    state: State<'_, SheetDesktopState>,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    Ok(service.create_document().into())
}

#[tauri::command]
pub fn sheet_get_document(
    state: State<'_, SheetDesktopState>,
    document_id: String,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .get_document(&document_id)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_set_text(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    worksheet_id: String,
    reference: String,
    value: String,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .set_text(&document_id, &worksheet_id, &reference, &value)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_set_number(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    worksheet_id: String,
    reference: String,
    value: f64,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .set_number(&document_id, &worksheet_id, &reference, value)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_set_boolean(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    worksheet_id: String,
    reference: String,
    value: bool,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .set_boolean(&document_id, &worksheet_id, &reference, value)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_set_formula(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    worksheet_id: String,
    reference: String,
    expression: String,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .set_formula(&document_id, &worksheet_id, &reference, &expression)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_get_cell_format(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    worksheet_id: String,
    reference: String,
) -> Result<SheetCellFormatDto, DesktopErrorDto> {
    let service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .cell_format(&document_id, &worksheet_id, &reference)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_set_cell_format(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    worksheet_id: String,
    reference: String,
    format: SheetCellFormatDto,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .set_cell_format(&document_id, &worksheet_id, &reference, format.into())
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_create_table(
    state: State<'_, SheetDesktopState>,
    request: SheetTableCreateRequestDto,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .create_table(
            &request.document_id,
            &request.worksheet_id,
            request.range.into(),
        )
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_remove_table(
    state: State<'_, SheetDesktopState>,
    request: SheetTableRemoveRequestDto,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .remove_table(&request.document_id, &request.table_id)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_create_conditional_format(
    state: State<'_, SheetDesktopState>,
    request: SheetConditionalFormatCreateRequestDto,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .create_conditional_format(
            &request.document_id,
            &request.worksheet_id,
            request.range.into(),
            request.condition.into(),
            request.style.into(),
        )
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_remove_conditional_format(
    state: State<'_, SheetDesktopState>,
    request: SheetConditionalFormatRemoveRequestDto,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .remove_conditional_format(&request.document_id, &request.rule_id)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_get_conditional_format_matches(
    state: State<'_, SheetDesktopState>,
    request: SheetConditionalFormatMatchesRequestDto,
) -> Result<Vec<SheetConditionalFormatMatchDto>, DesktopErrorDto> {
    let service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .conditional_format_matches(
            &request.document_id,
            &request.worksheet_id,
            request.range.into(),
        )
        .map(|items| items.into_iter().map(Into::into).collect())
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_create_chart(
    state: State<'_, SheetDesktopState>,
    request: SheetChartCreateRequestDto,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .create_chart(
            &request.document_id,
            &request.worksheet_id,
            request.chart_type.into(),
            &request.title,
            request.start_row,
            request.end_row,
            request.category_column,
            request.value_column,
        )
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_remove_chart(
    state: State<'_, SheetDesktopState>,
    request: SheetChartRemoveRequestDto,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .remove_chart(&request.document_id, &request.chart_id)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_get_chart_data(
    state: State<'_, SheetDesktopState>,
    request: SheetChartDataRequestDto,
) -> Result<SheetChartDataDto, DesktopErrorDto> {
    let service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .chart_data(&request.document_id, &request.chart_id)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_get_range_summary(
    state: State<'_, SheetDesktopState>,
    request: SheetRangeSummaryRequestDto,
) -> Result<SheetRangeSummaryDto, DesktopErrorDto> {
    let service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .range_summary(
            &request.document_id,
            &request.worksheet_id,
            request.range.into(),
        )
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_query_rows(
    state: State<'_, SheetDesktopState>,
    request: SheetRowQueryRequestDto,
) -> Result<SheetRowQueryResultDto, DesktopErrorDto> {
    let service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    let filter = request.filter.map(Into::into);
    service
        .query_rows(
            &request.document_id,
            &request.worksheet_id,
            request.range.into(),
            filter.as_ref(),
            request.sort.map(Into::into),
        )
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_get_evaluated_cell(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    worksheet_id: String,
    reference: String,
) -> Result<Option<SheetCellDto>, DesktopErrorDto> {
    let service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .evaluated_cell(&document_id, &worksheet_id, &reference)
        .map(|cell| cell.map(Into::into))
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_clear_cell(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    worksheet_id: String,
    reference: String,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .clear_cell(&document_id, &worksheet_id, &reference)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_open_document(
    state: State<'_, SheetDesktopState>,
    path: String,
) -> Result<SheetOpenDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    let (document, path) = service.open_document(&path)?;
    Ok(SheetOpenDto {
        document: document.into(),
        path,
    })
}

#[tauri::command]
pub fn sheet_save_document(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    expected_revision: u64,
    path: String,
) -> Result<SheetSaveReceiptDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .save_document(&document_id, expected_revision, &path)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_save_document_as(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    expected_revision: u64,
    path: String,
) -> Result<SheetSaveReceiptDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .save_document_as(&document_id, expected_revision, &path)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_close_document(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    expected_revision: u64,
    discard_unsaved: bool,
) -> Result<bool, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .close_document(&document_id, expected_revision, discard_unsaved)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_history_availability(
    state: State<'_, SheetDesktopState>,
    document_id: String,
) -> Result<SheetHistoryAvailabilityDto, DesktopErrorDto> {
    let service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    let (can_undo, can_redo) = service.history_availability(&document_id)?;
    Ok(SheetHistoryAvailabilityDto { can_undo, can_redo })
}

#[tauri::command]
pub fn sheet_undo(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    expected_revision: u64,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .undo(&document_id, expected_revision)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_redo(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    expected_revision: u64,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .redo(&document_id, expected_revision)
        .map(Into::into)
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_autosave_document(
    state: State<'_, SheetDesktopState>,
    document_id: String,
    expected_revision: u64,
) -> Result<Option<SheetAutosaveReceiptDto>, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .autosave_document(&document_id, expected_revision)
        .map(|receipt| receipt.map(Into::into))
        .map_err(Into::into)
}

#[tauri::command]
pub fn sheet_scan_recovery(
    state: State<'_, SheetDesktopState>,
) -> Result<SheetRecoveryScanDto, DesktopErrorDto> {
    let service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service.scan_recovery().map(Into::into).map_err(Into::into)
}

#[tauri::command]
pub fn sheet_restore_recovery(
    state: State<'_, SheetDesktopState>,
    snapshot_id: String,
    expected_revision: u64,
) -> Result<SheetDocumentDto, DesktopErrorDto> {
    let mut service = state
        .lock()
        .map_err(|_| DesktopErrorDto::new(ERROR_STATE_LOCK))?;
    service
        .restore_recovery(&snapshot_id, expected_revision)
        .map(Into::into)
        .map_err(Into::into)
}

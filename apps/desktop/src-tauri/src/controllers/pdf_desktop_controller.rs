// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/controllers/pdf_desktop_controller.rs
// Amac: PDF goruntuleyici Tauri komutlarini tek servis uzerinden yonetir
// Modul - FileType: Controller - Rust
// Version: 0.1.0
// Aciklama: Native open, session status, binary PNG and close
// Bagimli Oldugu Katman: Controller -> Service -> Tool -> View

use std::sync::{Mutex, TryLockError};

use tauri::{AppHandle, Manager, State, ipc::Response};

use crate::config::constants::{ERROR_PDF_VIEWER_BUSY, ERROR_PDF_VIEWER_WORKER, ERROR_STATE_LOCK};
use crate::services::pdf_desktop_service::PdfDesktopService;
use crate::tools::pdf_open_dialog_tool::pick_pdf_reader;
use crate::views::error_dto::DesktopErrorDto;
use crate::views::pdf_viewer_dto::PdfDocumentDto;

pub type PdfDesktopState = Mutex<PdfDesktopService>;

// @dev-id TO-PDF-IPC-001
// One exclusive operation per viewer, including the selection dialog.
// A busy request fails instead of queuing stale render or close operations.
fn with_service<T>(
    state: &PdfDesktopState,
    operation: impl FnOnce(&mut PdfDesktopService) -> Result<T, DesktopErrorDto>,
) -> Result<T, DesktopErrorDto> {
    let mut service = state.try_lock().map_err(|error| {
        DesktopErrorDto::new(match error {
            TryLockError::WouldBlock => ERROR_PDF_VIEWER_BUSY,
            TryLockError::Poisoned(_) => ERROR_STATE_LOCK,
        })
    })?;
    operation(&mut service)
}

#[tauri::command]
pub async fn pdf_open_document(app: AppHandle) -> Result<Option<PdfDocumentDto>, DesktopErrorDto> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<PdfDesktopState>();
        with_service(state.inner(), |service| {
            let Some(reader) = pick_pdf_reader(&app)? else {
                return Ok(None);
            };
            let document = service.open(reader)?;
            Ok(Some(document.into()))
        })
    })
    .await
    .map_err(|_| DesktopErrorDto::new(ERROR_PDF_VIEWER_WORKER))?
}

#[tauri::command]
pub fn pdf_get_document(
    state: State<'_, PdfDesktopState>,
) -> Result<Option<PdfDocumentDto>, DesktopErrorDto> {
    with_service(state.inner(), |service| {
        Ok(service.document().map(Into::into))
    })
}

#[tauri::command]
pub async fn pdf_render_page(
    app: AppHandle,
    page_index: u32,
    zoom: f64,
    antialias: bool,
) -> Result<Response, DesktopErrorDto> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<PdfDesktopState>();
        with_service(state.inner(), |service| {
            let preview = service.preview(page_index, zoom, antialias)?;
            Ok(Response::new(preview.png))
        })
    })
    .await
    .map_err(|_| DesktopErrorDto::new(ERROR_PDF_VIEWER_WORKER))?
}

#[tauri::command]
pub fn pdf_close_document(state: State<'_, PdfDesktopState>) -> Result<(), DesktopErrorDto> {
    with_service(state.inner(), |service| {
        service.close();
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewer_rejects_concurrent_operations_without_waiting() {
        let state = PdfDesktopState::new(PdfDesktopService::new());
        let guard = state.lock().unwrap();
        let error = with_service(&state, |_| Ok(())).unwrap_err();
        assert_eq!(error.code, ERROR_PDF_VIEWER_BUSY);
        drop(guard);
        assert!(with_service(&state, |_| Ok(())).is_ok());
    }
}

// Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/tools/pdf_open_dialog_tool.rs
// Amac: Kullanici tarafindan secilen PDF dosyasini salt okunur acar
// Modul - FileType: Tool - Rust
// Version: 0.1.0
// Aciklama: Native selection only; no arbitrary renderer-supplied path
// Bagimli Oldugu Katman: Tool -> Config

use std::fs::File;

use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::config::constants::{PDF_VIEWER_FILE_EXTENSION, PDF_VIEWER_FILE_FILTER};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfOpenError {
    InvalidPath,
    ReadFailed,
}

/// Must be called off the main thread. Cancellation has no side effect.
///
/// # Errors
/// Rejects nonlocal selections and unreadable or nonregular files.
pub fn pick_pdf_reader(app: &AppHandle) -> Result<Option<File>, PdfOpenError> {
    let Some(selected) = app
        .dialog()
        .file()
        .add_filter(PDF_VIEWER_FILE_FILTER, &[PDF_VIEWER_FILE_EXTENSION])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = selected
        .into_path()
        .map_err(|_| PdfOpenError::InvalidPath)?;
    if !path.is_file() {
        return Err(PdfOpenError::InvalidPath);
    }
    let file = File::open(path).map_err(|_| PdfOpenError::ReadFailed)?;
    if !file
        .metadata()
        .map_err(|_| PdfOpenError::ReadFailed)?
        .is_file()
    {
        return Err(PdfOpenError::InvalidPath);
    }
    Ok(Some(file))
}

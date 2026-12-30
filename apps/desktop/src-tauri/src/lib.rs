// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/lib.rs
// # 📌 Amac: Turkuaz Office Desktop Tauri runtime composition rootunu kurar
// # 📌 Modul - FileType: Desktop - Rust
// # Version: 0.11.0
// File lock lifecycle revision: P0.13.3 (shared module contract unchanged)
// Writer recovery revision: P0.41 (shared module contract unchanged)
// # Aciklama: Suite launch hedefi, Writer/Sheet state, chart dahil IPC controller ve Tauri Builder kaydini merkezi baslatir
// Bagimli Oldugu Katman: Controller -> Service

use std::sync::Mutex;

use tauri::Manager;

use controllers::desktop_launch_controller::desktop_get_launch_module;
use controllers::sheet_desktop_controller::{
    sheet_autosave_document, sheet_close_document, sheet_history_availability, sheet_open_document,
    sheet_redo, sheet_restore_recovery, sheet_save_document, sheet_save_document_as,
    sheet_scan_recovery, sheet_undo,
};
use controllers::sheet_desktop_controller::{
    sheet_clear_cell, sheet_create_chart, sheet_create_conditional_format, sheet_create_document,
    sheet_create_table, sheet_get_cell_format, sheet_get_chart_data,
    sheet_get_conditional_format_matches, sheet_get_document, sheet_get_evaluated_cell,
    sheet_get_range_summary, sheet_query_rows, sheet_remove_chart, sheet_remove_conditional_format,
    sheet_remove_table, sheet_set_boolean, sheet_set_cell_format, sheet_set_formula,
    sheet_set_number, sheet_set_text,
};
use controllers::writer_desktop_controller::{
    writer_acknowledge_external_change, writer_apply_character_style,
    writer_apply_paragraph_alignment, writer_clear_document_recovery,
    writer_compare_recovery_snapshot, writer_create_document, writer_create_document_from_template,
    writer_create_recovery_snapshot, writer_discard_recovery_snapshot, writer_export_docx,
    writer_export_pdf, writer_get_asset, writer_get_file_session, writer_import_docx,
    writer_insert_image_data, writer_list_journal_segments, writer_list_recent_files,
    writer_list_recovery_snapshots, writer_list_templates, writer_merge_with_previous,
    writer_open_document, writer_prepare_journal_recovery, writer_record_recent_file, writer_redo,
    writer_reload_from_disk, writer_replace_all_ranges, writer_replace_paragraph_text,
    writer_replace_range_with_styled_runs, writer_restore_recovery_snapshot, writer_save_document,
    writer_split_paragraph, writer_take_startup_file, writer_undo,
};
use services::sheet_desktop_service::SheetDesktopService;
use services::writer_desktop_service::WriterDesktopService;
use tools::desktop_launch_tool::DesktopLaunchTool;

pub mod config;
pub mod controllers;
pub mod repositories;
pub mod services;
pub mod tools;
pub mod views;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let writer_service = WriterDesktopService::new();
    // Share the same validated pending file decision with the one-shot
    // Writer service; the window title and IPC cannot diverge.
    let launch_module = DesktopLaunchTool::from_environment(writer_service.has_startup_file());
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(writer_service))
        .manage(Mutex::new(SheetDesktopService::new()))
        .manage(launch_module)
        .setup(move |app| {
            if let Some(window) = app.get_webview_window("main") {
                window.set_title(launch_module.window_title())?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_get_launch_module,
            sheet_create_document,
            sheet_open_document,
            sheet_save_document,
            sheet_save_document_as,
            sheet_close_document,
            sheet_history_availability,
            sheet_undo,
            sheet_redo,
            sheet_autosave_document,
            sheet_scan_recovery,
            sheet_restore_recovery,
            sheet_create_table,
            sheet_create_chart,
            sheet_remove_chart,
            sheet_get_chart_data,
            sheet_create_conditional_format,
            sheet_remove_conditional_format,
            sheet_remove_table,
            sheet_get_conditional_format_matches,
            sheet_get_document,
            sheet_get_cell_format,
            sheet_set_cell_format,
            sheet_query_rows,
            sheet_get_evaluated_cell,
            sheet_get_range_summary,
            sheet_set_text,
            sheet_set_number,
            sheet_set_boolean,
            sheet_set_formula,
            sheet_clear_cell,
            writer_take_startup_file,
            writer_list_recent_files,
            writer_record_recent_file,
            writer_list_templates,
            writer_create_document_from_template,
            writer_create_document,
            writer_open_document,
            writer_import_docx,
            writer_export_docx,
            writer_export_pdf,
            writer_save_document,
            writer_get_file_session,
            writer_acknowledge_external_change,
            writer_reload_from_disk,
            writer_list_journal_segments,
            writer_prepare_journal_recovery,
            writer_list_recovery_snapshots,
            writer_create_recovery_snapshot,
            writer_restore_recovery_snapshot,
            writer_compare_recovery_snapshot,
            writer_discard_recovery_snapshot,
            writer_clear_document_recovery,
            writer_get_asset,
            writer_insert_image_data,
            writer_replace_paragraph_text,
            writer_replace_range_with_styled_runs,
            writer_replace_all_ranges,
            writer_apply_character_style,
            writer_apply_paragraph_alignment,
            writer_split_paragraph,
            writer_merge_with_previous,
            writer_undo,
            writer_redo,
        ])
        .build(tauri::generate_context!())
        .expect("desktop.tauri_runtime_failed")
        .run(|handle, event| {
            // Unlike ExitRequested, Exit cannot be cancelled by the user's
            // unsaved changes prompt. Do not release leases on window close
            // requests, module switching or failed save/discard decisions.
            if matches!(event, tauri::RunEvent::Exit) {
                let writer_cleanup = handle
                    .state::<Mutex<WriterDesktopService>>()
                    .lock()
                    .map(|mut service| service.release_application_lock().is_ok())
                    .unwrap_or(false);
                let sheet_cleanup = handle
                    .state::<Mutex<SheetDesktopService>>()
                    .lock()
                    .map(|mut service| service.release_application_locks().is_ok())
                    .unwrap_or(false);
                if !writer_cleanup {
                    eprintln!("desktop.writer_lock_cleanup_failed");
                }
                if !sheet_cleanup {
                    eprintln!("desktop.sheet_lock_cleanup_failed");
                }
            }
        });
}

// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/services/mod.rs
// # 📌 Amac: Desktop Rust shell Service modullerini disari acar
// # 📌 Modul - FileType: Service - Rust
// # Version: 0.4.1
// # Aciklama: Writer Desktop edit, Sheet session, local storage ve recovery Service erisim noktalaridir
// Bagimli Oldugu Katman: Service

pub mod recent_files_service;
pub mod sheet_desktop_service;
pub mod sheet_recovery_service;
pub mod sheet_storage_service;
pub mod startup_file_service;
pub mod writer_desktop_service;
pub mod writer_docx_service;
pub mod writer_file_session_service;
pub mod writer_pdf_service;
pub mod writer_storage_service;

pub mod writer_recovery_journal_service;
pub mod writer_recovery_service;

// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/config/constants.rs
// # 📌 Amac: Desktop Rust shell error code ve state sabitlerini merkezi tutar
// # 📌 Modul - FileType: Config - Rust
// # Version: 0.13.3
// # Aciklama: Writer, Sheet, storage, recovery ve Service katmanlarinda magic string kullanilmasini engeller
// Bagimli Oldugu Katman: Config

pub const ERROR_STATE_LOCK: &str = "desktop.state_lock";
pub const ERROR_DOCUMENT_NOT_FOUND: &str = "writer.document_not_found";
pub const ERROR_PARAGRAPH_NOT_FOUND: &str = "writer.paragraph_not_found";
pub const ERROR_RUN_NOT_FOUND: &str = "writer.run_not_found";
pub const ERROR_ASSET_NOT_FOUND: &str = "writer.asset_not_found";
pub const ERROR_NOTHING_TO_UNDO: &str = "writer.nothing_to_undo";
pub const ERROR_NOTHING_TO_REDO: &str = "writer.nothing_to_redo";
pub const ERROR_COMMAND_FAILED: &str = "writer.command_failed";
pub const ERROR_DOCUMENT_REVISION_CONFLICT: &str = "writer.document_revision_conflict";
pub const MAX_WRITER_PASTE_PARAGRAPHS: usize = 1024;
pub const ERROR_INVALID_REPLACE_BATCH: &str = "writer.invalid_replace_batch";
pub const ERROR_TEMPLATE_INVALID: &str = "writer.template_invalid";
pub const ERROR_TEMPLATE_NOT_FOUND: &str = "writer.template_not_found";
pub const ERROR_INVALID_OFFSET: &str = "writer.invalid_offset";
pub const ERROR_FILE_PATH_INVALID: &str = "writer.file_path_invalid";
pub const ERROR_FILE_EXTENSION_INVALID: &str = "writer.file_extension_invalid";
pub const ERROR_FILE_READ_FAILED: &str = "writer.file_read_failed";
pub const ERROR_FILE_WRITE_FAILED: &str = "writer.file_write_failed";
pub const ERROR_TKO_INVALID: &str = "writer.tko_invalid";
pub const ERROR_TKO_FUTURE_SCHEMA: &str = "writer.tko_future_schema";
pub const ERROR_TKO_MIGRATION_REQUIRED: &str = "writer.tko_migration_required";
pub const ERROR_DOCX_INVALID: &str = "writer.docx_invalid";
pub const ERROR_DOCX_UNSUPPORTED: &str = "writer.docx_unsupported";
pub const ERROR_PDF_EXPORT_FAILED: &str = "writer.pdf_export_failed";
pub const ERROR_PDF_FONT_UNAVAILABLE: &str = "writer.pdf_font_unavailable";
pub const ERROR_PDF_UNSUPPORTED: &str = "writer.pdf_unsupported";
pub const ERROR_RECENT_FILES_READ_FAILED: &str = "writer.recent_files_read_failed";
pub const ERROR_RECENT_FILES_WRITE_FAILED: &str = "writer.recent_files_write_failed";
pub const ERROR_RECENT_FILES_INVALID: &str = "writer.recent_files_invalid";

pub const ERROR_SHEET_DOCUMENT_NOT_FOUND: &str = "sheet.document_not_found";
pub const ERROR_SHEET_REVISION_CONFLICT: &str = "sheet.revision_conflict";
pub const ERROR_SHEET_REVISION_EXHAUSTED: &str = "sheet.revision_exhausted";
pub const ERROR_SHEET_FILE_EXTENSION_INVALID: &str = "sheet.file_extension_invalid";
pub const ERROR_SHEET_FILE_PATH_INVALID: &str = "sheet.file_path_invalid";
pub const ERROR_SHEET_FILE_READ_FAILED: &str = "sheet.file_read_failed";
pub const ERROR_SHEET_FILE_WRITE_FAILED: &str = "sheet.file_write_failed";
pub const ERROR_SHEET_FILE_LOCKED: &str = "sheet.file_locked";
pub const ERROR_SHEET_EXTERNAL_CHANGE_CONFLICT: &str = "sheet.external_change_conflict";
pub const ERROR_SHEET_TKO_INVALID: &str = "sheet.tko_invalid";
pub const ERROR_SHEET_TKO_FUTURE_SCHEMA: &str = "sheet.tko_future_schema";
pub const ERROR_SHEET_TKO_MIGRATION_REQUIRED: &str = "sheet.tko_migration_required";
pub const ERROR_SHEET_DOCUMENT_ALREADY_LOADED: &str = "sheet.document_already_loaded";
pub const ERROR_SHEET_SAVE_AS_REQUIRED: &str = "sheet.save_as_required";
pub const ERROR_SHEET_SAVE_AS_SAME_PATH: &str = "sheet.save_as_same_path";
pub const ERROR_SHEET_UNSAVED_CHANGES: &str = "sheet.unsaved_changes";
pub const ERROR_SHEET_RECOVERY_INVALID: &str = "sheet.recovery_invalid";
pub const ERROR_SHEET_RECOVERY_NOT_FOUND: &str = "sheet.recovery_not_found";
pub const ERROR_SHEET_RECOVERY_SCAN_LIMIT: &str = "sheet.recovery_scan_limit";
pub const ERROR_SHEET_RECOVERY_CLEANUP_REQUIRED: &str = "sheet.recovery_cleanup_required";
pub const ERROR_SHEET_RECOVERY_ALREADY_OWNED: &str = "sheet.recovery_already_owned";
pub const ERROR_SHEET_NOTHING_TO_UNDO: &str = "sheet.nothing_to_undo";
pub const ERROR_SHEET_NOTHING_TO_REDO: &str = "sheet.nothing_to_redo";
pub const ERROR_SHEET_WORKSHEET_NOT_FOUND: &str = "sheet.worksheet_not_found";
pub const ERROR_SHEET_INVALID_CELL_REFERENCE: &str = "sheet.invalid_cell_reference";
pub const ERROR_SHEET_CELL_TEXT_TOO_LONG: &str = "sheet.cell_text_too_long";
pub const ERROR_SHEET_CELL_NUMBER_NOT_FINITE: &str = "sheet.cell_number_not_finite";
pub const ERROR_SHEET_INVALID_FORMULA: &str = "sheet.invalid_formula";
pub const ERROR_SHEET_FORMULA_CYCLE: &str = "sheet.formula_cycle";
pub const ERROR_SHEET_FORMULA_DEPTH_EXCEEDED: &str = "sheet.formula_depth_exceeded";
pub const ERROR_SHEET_FORMULA_DIVISION_BY_ZERO: &str = "sheet.formula_division_by_zero";
pub const ERROR_SHEET_FORMULA_NON_NUMERIC_REFERENCE: &str = "sheet.formula_non_numeric_reference";
pub const ERROR_SHEET_FORMULA_RANGE_NOT_ALLOWED: &str = "sheet.formula_range_not_allowed";
pub const ERROR_SHEET_FORMULA_RANGE_TOO_LARGE: &str = "sheet.formula_range_too_large";
pub const ERROR_SHEET_FORMULA_RESULT_NOT_FINITE: &str = "sheet.formula_result_not_finite";
pub const ERROR_SHEET_INVALID_CELL_FORMAT: &str = "sheet.invalid_cell_format";
pub const ERROR_SHEET_INVALID_RANGE: &str = "sheet.invalid_range";
pub const ERROR_SHEET_QUERY_TOO_LARGE: &str = "sheet.query_too_large";
pub const ERROR_SHEET_INVALID_FILTER: &str = "sheet.invalid_filter";
pub const ERROR_SHEET_TABLE_NOT_FOUND: &str = "sheet.table_not_found";
pub const ERROR_SHEET_INVALID_TABLE_RANGE: &str = "sheet.invalid_table_range";
pub const ERROR_SHEET_TABLE_RANGE_OVERLAP: &str = "sheet.table_range_overlap";
pub const ERROR_SHEET_CONDITIONAL_FORMAT_NOT_FOUND: &str = "sheet.conditional_format_not_found";
pub const ERROR_SHEET_INVALID_CONDITIONAL_FORMAT: &str = "sheet.invalid_conditional_format";
pub const ERROR_SHEET_CONDITIONAL_FORMAT_LIMIT: &str = "sheet.conditional_format_limit";
pub const ERROR_SHEET_CHART_NOT_FOUND: &str = "sheet.chart_not_found";
pub const ERROR_SHEET_INVALID_CHART_TITLE: &str = "sheet.invalid_chart_title";
pub const ERROR_SHEET_INVALID_CHART_RANGE: &str = "sheet.invalid_chart_range";
pub const ERROR_SHEET_CHART_TOO_MANY_POINTS: &str = "sheet.chart_too_many_points";
pub const ERROR_SHEET_CHART_CATEGORY_NOT_TEXT: &str = "sheet.chart_category_not_text";
pub const ERROR_SHEET_CHART_VALUE_NOT_NUMERIC: &str = "sheet.chart_value_not_numeric";

pub const ERROR_FILE_LOCKED: &str = "writer.file_locked";
pub const ERROR_EXTERNAL_CHANGE_CONFLICT: &str = "writer.external_change_conflict";
pub const FILE_LOCK_SUFFIX: &str = "turkuaz.lock";
pub const MAX_FILE_LOCK_BYTES: u64 = 4096;
#[cfg(windows)]
pub const WINDOWS_FILE_ATTRIBUTE_HIDDEN: u32 = 0x0000_0002;
#[cfg(windows)]
pub const WINDOWS_FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
#[cfg(windows)]
pub const WINDOWS_FILE_SHARE_NONE: u32 = 0;
#[cfg(windows)]
pub const WINDOWS_ERROR_SHARING_VIOLATION: i32 = 32;
#[cfg(windows)]
pub const WINDOWS_ERROR_DELETE_PENDING: i32 = 303;

pub const ERROR_RECOVERY_INVALID: &str = "writer.recovery_invalid";
pub const ERROR_RECOVERY_NOT_FOUND: &str = "writer.recovery_not_found";
pub const ERROR_RECOVERY_READ_FAILED: &str = "writer.recovery_read_failed";
pub const ERROR_RECOVERY_WRITE_FAILED: &str = "writer.recovery_write_failed";
pub const APP_DIRECTORY_NAME: &str = "TurkuazOffice";
pub const LINUX_APP_DIRECTORY_NAME: &str = "turkuaz-office";
pub const TURKUAZLABS_DIRECTORY_NAME: &str = "TurkuazLabs";
pub const RECOVERY_DIRECTORY_NAME: &str = "recovery";
pub const SHEET_RECOVERY_DIRECTORY_NAME: &str = "sheet";
pub const MAX_SHEET_RECOVERY_SCAN_ENTRIES: usize = 256;
pub const MAX_SHEET_RECOVERY_ID_BYTES: usize = 96;
pub const RECOVERY_JOURNAL_DIRECTORY_NAME: &str = "writer-journal-preview";
pub const RECOVERY_JOURNAL_PREVIEW_ENV: &str = "TURKUAZ_OFFICE_RECOVERY_JOURNAL";
pub const RECENT_FILES_METADATA_NAME: &str = "recent-files.yml";
pub const RECENT_FILES_MAX_ENTRIES: usize = 12;
pub const MAX_RECENT_FILES_METADATA_BYTES: u64 = 65_536;
pub const RECOVERY_SNAPSHOT_PREFIX: &str = "snapshot-";
pub const RECOVERY_SNAPSHOT_HASH_VERSION: &str = "2";
pub const RECOVERY_SNAPSHOT_EXTENSION: &str = "tko";
pub const RECOVERY_METADATA_EXTENSION: &str = "yml";
pub const RECOVERY_MAX_SNAPSHOTS_PER_DOCUMENT: usize = 5;
pub const RECOVERY_MAX_AGE_SECONDS: u64 = 604_800;
pub const MAX_RECOVERY_METADATA_BYTES: u64 = 65_536;
pub const RECOVERY_JOURNAL_VERSION: u32 = 1;
pub const MAX_RECOVERY_JOURNAL_RECORDS: usize = 256;
pub const MAX_RECOVERY_JOURNAL_PAYLOAD_BYTES: usize = 65_536;
pub const MAX_RECOVERY_JOURNAL_BYTES: u64 = 1_048_576;
pub const MAX_RECOVERY_JOURNAL_DOCUMENT_ID_BYTES: usize = 128;
pub const MAX_RECOVERY_JOURNAL_RECEIPT_BYTES: u64 = 4096;
pub const RECOVERY_JOURNAL_GENERATION_PREFIX: &str = "journal-";
pub const RECOVERY_JOURNAL_DATA_SUFFIX: &str = ".data.yml";
pub const RECOVERY_JOURNAL_RECEIPT_SUFFIX: &str = ".head.yml";
pub const RECOVERY_JOURNAL_LOCK_FILE: &str = "journal.lock";
pub const RECOVERY_JOURNAL_SESSION_LOCK_FILE: &str = "session.lock";
pub const RECOVERY_JOURNAL_SAVED_FILE: &str = "saved.head.yml";
pub const RECOVERY_JOURNAL_CHECKPOINT_FILE: &str = "checkpoint.tko";
pub const RECOVERY_JOURNAL_SEGMENT_PREFIX: &str = "segment-";
pub const MAX_RECOVERY_JOURNAL_SCAN_ENTRIES: usize = 1024;
pub const MAX_RECOVERY_JOURNAL_DISCOVERY_ATTEMPTS: usize = 8;
pub const MAX_RECOVERY_JOURNAL_SEGMENTS: usize = 16;
pub const RECOVERY_JOURNAL_PARAGRAPH_PREFIX: &str = "paragraph-v1\n";
pub const RECOVERY_JOURNAL_RUN_TEXT_PREFIX: &str = "run-text-v1\n";
pub const RECOVERY_JOURNAL_BLOCK_PREFIX: &str = "paragraph-splice-v1\n";
pub const WINDOWS_LOCAL_APP_DATA_ENV: &str = "LOCALAPPDATA";
pub const XDG_STATE_HOME_ENV: &str = "XDG_STATE_HOME";
pub const HOME_DIRECTORY_ENV: &str = "HOME";
pub const LINUX_LOCAL_STATE_SEGMENTS: &[&str] = &[".local", "state"];
pub const MACOS_APP_SUPPORT_SEGMENTS: &[&str] = &["Library", "Application Support"];

pub const SAFE_SAVE_TEMP_SUFFIX: &str = "turkuaz-save.tmp";
pub const SAFE_SAVE_BACKUP_SUFFIX: &str = "turkuaz-save.bak";

pub const CURRENT_DIRECTORY_PATH: &str = ".";
pub const STARTUP_ARGUMENT_FLAG_PREFIX: &str = "-";
pub const WINDOWS_VERBATIM_PATH_PREFIX: &str = r"\\?\";
pub const WINDOWS_VERBATIM_UNC_PATH_PREFIX: &str = r"\\?\UNC\";
pub const WINDOWS_UNC_PATH_PREFIX: &str = r"\\";

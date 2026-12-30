// # 📄 Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/src/config/constants.rs
// # 📌 Amac: Sheet grid, formula, format, table, conditional formatting, function library ve query limitlerini merkezi tanimlar
// # 📌 Modul - FileType: Config - Rust
// Version: 0.8.0
// Aciklama: XLSX uyumlu grid sinirlari ile formula, format, conditional formatting, function library ve query validation degerlerini magic string/sayidan ayirir
// Bagimli Oldugu Katman: Config

pub const SHEET_DOCUMENT_ID_PREFIX: &str = "sheet-document";
pub const WORKSHEET_ID_PREFIX: &str = "worksheet";
pub const CHART_ID_PREFIX: &str = "chart";
pub const CONDITIONAL_FORMAT_RULE_ID_PREFIX: &str = "conditional-format";
pub const TABLE_ID_PREFIX: &str = "table";

pub const DEFAULT_WORKSHEET_NAME: &str = "Sheet1";
pub const DEFAULT_TABLE_NAME_PREFIX: &str = "Table";

pub const MAX_SHEET_ROWS: u32 = 1_048_576;
pub const MAX_SHEET_COLUMNS: u32 = 16_384;
pub const MAX_CELL_TEXT_LENGTH: usize = 32_767;
pub const MAX_WORKSHEET_NAME_LENGTH: usize = 31;

pub const FORMULA_PREFIX: char = '=';
pub const MAX_FORMULA_LENGTH: usize = 4_096;
pub const MAX_FORMULA_PARSE_DEPTH: usize = 64;
pub const MAX_FORMULA_OPERATIONS: usize = 128;
pub const MAX_FORMULA_EVALUATION_DEPTH: usize = 64;
pub const MAX_FORMULA_FUNCTION_ARGUMENTS: usize = 64;
pub const MAX_FORMULA_RANGE_CELLS: usize = 100_000;

pub const FORMULA_FUNCTION_SUM: &str = "SUM";
pub const FORMULA_FUNCTION_AVERAGE: &str = "AVERAGE";
pub const FORMULA_FUNCTION_MIN: &str = "MIN";
pub const FORMULA_FUNCTION_MAX: &str = "MAX";
pub const FORMULA_FUNCTION_IF: &str = "IF";

pub const MAX_CELL_DECIMAL_PLACES: u8 = 12;
pub const MAX_SHEET_QUERY_ROWS: usize = 100_000;
pub const MAX_CONDITIONAL_FORMAT_RULES: usize = 512;

pub const MAX_CHART_TITLE_LENGTH: usize = 128;
pub const MAX_CHART_POINTS: usize = 1_000;

// Native Sheet TKO v1 profile bounds (separate from grid limits).
pub const SHEET_DOCUMENT_KIND: &str = "sheet";
pub const TKO_SHEET_CONTENT_ENTRY: &str = "content/sheet.yml";
pub const SHEET_TKO_FORMAT_VERSION: u32 = 1;
pub const MAX_SHEET_TKO_WORKSHEETS: usize = 256;
pub const MAX_SHEET_TKO_TABLES: usize = 1_024;
pub const MAX_SHEET_TKO_CHARTS: usize = 1_024;

// Session-only inverse edits; no full workbook snapshots retained.
pub const MAX_SHEET_HISTORY_ENTRIES: usize = 100;

// Exact integer range shared by native YAML and JavaScript document revisions.
pub const MAX_SHEET_REVISION: u64 = 9_007_199_254_740_991;

// In-memory collaboration authority limits. Lease deadlines use server ticks,
// never workstation wall clocks or timestamps supplied by remote clients.
pub const SHEET_CELL_LEASE_TTL_MS: u64 = 30_000;
pub const MAX_SHEET_COLLAB_SESSIONS: usize = 256;
pub const MAX_SHEET_COLLAB_BATCH_CELLS: usize = 256;
pub const MAX_SHEET_COLLAB_LOCKED_CELLS: usize = 1_024;

// Host-owned append-only collaboration journal v1. These are pilot bounds;
// compaction and durable storage provisioning remain separate host duties.
pub const SHEET_COLLAB_JOURNAL_VERSION: u32 = 1;
pub const SHEET_COLLAB_JOURNAL_MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const SHEET_COLLAB_JOURNAL_MAX_OPERATIONS: usize = 4_096;
pub const SHEET_COLLAB_ID_HEX_LENGTH: usize = 32;
pub const SHEET_COLLAB_PRINCIPAL_MAX_BYTES: usize = 128;
pub const SHEET_COLLAB_JOURNAL_HEADER: &str = "header.yml";
pub const SHEET_COLLAB_JOURNAL_SNAPSHOT: &str = "snapshot.tko";
pub const SHEET_COLLAB_JOURNAL_OPERATION: &str = "operation.yml";

// Trusted host pilot bounds; admission never grants implicit access.
pub const MAX_SHEET_COLLAB_HOST_DOCUMENTS: usize = 64;
pub const MAX_SHEET_COLLAB_HOST_CONNECTIONS: usize = 256;
pub const MAX_SHEET_COLLAB_HOST_GRANTS_PER_DOCUMENT: usize = 256;

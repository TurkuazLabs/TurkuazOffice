// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/config.rs
// Amac: PDF ingress limitlerini tanimlar
// Modul - FileType: Config - Rust
// Version: 0.5.0
// Aciklama: Strict header/trailer ve bounded read kontrati
// Bagimli Oldugu Katman: Config

pub const MAX_PDF_INPUT_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const MAX_TRAILER_BYTES: usize = 1024;
pub(crate) const PDF_HEADER: &[u8] = b"%PDF-";
pub(crate) const START_XREF: &[u8] = b"startxref";
pub(crate) const END_MARKER: &[u8] = b"%%EOF";

/// Strict initial classic cross-reference profile, not an ISO maximum.
pub const MAX_CLASSIC_XREF_ENTRIES: usize = 100_000;
pub(crate) const MAX_XREF_CONTROL_LINE_BYTES: usize = 64;
pub(crate) const XREF_ENTRY_BYTES: usize = 20;

/// Maximum inspected prefix of each indirect object header.
pub const MAX_OBJECT_HEADER_BYTES: usize = 128;

/// Strict initial trailer dictionary resource limits.
pub const MAX_TRAILER_DICTIONARY_BYTES: usize = 64 * 1024;
pub const MAX_DIRECT_VALUE_DEPTH: usize = 16;
pub const MAX_DIRECT_VALUE_NODES: usize = 4096;

/// Strict maximum span of a non-stream dictionary object and its padding.
pub const MAX_DICTIONARY_OBJECT_BYTES: usize = 64 * 1024;

/// Maximum number of edges from the root to a page-tree node.
pub const MAX_PAGE_TREE_DEPTH: usize = 64;

/// Strict numeric token and page-coordinate limits, not PDF format maxima.
pub const MAX_REAL_TOKEN_BYTES: usize = 64;
pub const MAX_PAGE_COORDINATE: f64 = 1_000_000_000.0;
pub const MAX_PAGE_USER_UNIT: f64 = 75_000.0;

/// Strict raw content limits; decoded content requires a separate budget.
pub const MAX_CONTENT_STREAM_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_PAGE_CONTENT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_PAGE_CONTENT_STREAMS: usize = 4096;
/// Aggregate parsed stream dictionary prefix budget per page.
pub const MAX_PAGE_STREAM_METADATA_BYTES: usize = 2 * 1024 * 1024;

/// Strict decoded output and filter work limits for one selected page.
pub const MAX_DECODED_CONTENT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_CONTENT_FILTERS: usize = 8;
pub const MAX_CONTENT_DECODE_WORK_BYTES: usize = 64 * 1024 * 1024;

/// Fixed scratch buffer for incremental zlib decoding.
pub(crate) const FLATE_OUTPUT_CHUNK_BYTES: usize = 8 * 1024;

/// Strict maximum decoded predictor row size.
pub(crate) const MAX_PREDICTOR_ROW_BYTES: usize = 1024 * 1024;

/// Strict content syntax budgets per selected page.
pub const MAX_CONTENT_INSTRUCTIONS: usize = 100_000;
pub const MAX_CONTENT_OPERAND_NODES: usize = 200_000;
pub const MAX_CONTENT_OPERANDS: usize = 64;
pub const MAX_CONTENT_OPERAND_BYTES: usize = 64 * 1024;

/// Strict numeric and stack bounds for the initial graphics-state profile.
pub const MAX_GRAPHICS_STATE_DEPTH: usize = 64;
pub const MAX_GRAPHICS_DASH_ENTRIES: usize = 64;
pub const MAX_GRAPHICS_NUMBER: f64 = 1_000_000_000.0;

/// Aggregate path construction and paint-record limits per selected page.
pub const MAX_VECTOR_SEGMENTS: usize = 100_000;
pub const MAX_VECTOR_PAINTS: usize = 8192;

/// Strict viewport policy, not PDF format maxima.
pub const MIN_VIEWPORT_DPI: f64 = 36.0;
pub const MAX_VIEWPORT_DPI: f64 = 1200.0;
pub const MIN_VIEWPORT_ZOOM: f64 = 0.01;
pub const MAX_VIEWPORT_ZOOM: f64 = 64.0;
pub const MAX_VIEWPORT_DIMENSION: u32 = 32_768;
pub const MAX_VIEWPORT_PIXELS: u64 = 64 * 1024 * 1024;
pub(crate) const MIN_VIEWPORT_SCALE: f64 = 1.0e-9;
pub(crate) const POINTS_PER_INCH: f64 = 72.0;
pub(crate) const MAX_PROJECTED_COORDINATE: f64 = 1.0e12;

/// Initial opaque raster allocation and operation limits.
pub const MAX_RASTER_PIXELS: u64 = 16 * 1024 * 1024;
pub const MAX_RASTER_WORK: u64 = 64 * 1024 * 1024;

/// Device-space flatness and bounded adaptive cubic subdivision.
pub(crate) const CURVE_FLATNESS_PIXELS: f64 = 0.25;
pub const MAX_CURVE_SUBDIVISION_DEPTH: u8 = 18;
pub const MAX_RASTER_EDGES: usize = 200_000;

/// Maximum polygon sides for one round cap or join.
pub(crate) const MAX_ROUND_STROKE_SEGMENTS: u32 = 4096;

/// Strict per-paint dash splitting budget, including gap-only intervals.
pub(crate) const MAX_DASH_STEPS: usize = 100_000;
pub(crate) const DASH_STEP_WORK: u64 = 16;

/// Nominal device-space width of a PDF zero-width linear stroke.
pub(crate) const HAIRLINE_WIDTH_PIXELS: f64 = 1.0;

/// Fixed 2x2 supersampling grid for the optional antialiased preview.
pub(crate) const ANTIALIAS_GRID: u32 = 2;

/// Maximum complete encoded PNG size, including chunk overhead.
pub const MAX_PNG_OUTPUT_BYTES: usize = 64 * 1024 * 1024;

/// Strict number of font bindings in one selected page resource dictionary.
pub const MAX_PAGE_FONT_RESOURCES: usize = 64;

/// Strict byte length of a glyph name in a simple-font encoding.
pub(crate) const MAX_GLYPH_NAME_BYTES: usize = 127;
/// Maximum Difference entries: one reset and one name for each byte code.
pub(crate) const MAX_FONT_DIFFERENCE_ITEMS: usize = 512;

/// Simple font width units per text-space unit.
pub(crate) const SIMPLE_FONT_WIDTH_SCALE: f64 = 1000.0;
/// Strict number of character slots in a simple font.
pub(crate) const SIMPLE_FONT_CODE_COUNT: usize = 256;

/// Maximum positioned glyph records per selected page.
pub(crate) const MAX_PAGE_TEXT_GLYPHS: usize = 100_000;

/// Maximum UTF-8 text output per selected page, independent of glyph count.
pub(crate) const MAX_PAGE_UNICODE_BYTES: usize = 4 * 1024 * 1024;

/// Strict simple-font ToUnicode CMap parser limits, not PDF format maxima.
pub(crate) const MAX_SIMPLE_CMAP_BYTES: usize = 256 * 1024;
pub(crate) const MAX_CMAP_BLOCK_ENTRIES: usize = 100;
pub(crate) const MAX_CMAP_DESTINATION_BYTES: usize = 64;

/// Strict initial standalone TrueType resource policy, not format maxima.
pub(crate) const MAX_TRUETYPE_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const MAX_TRUETYPE_TABLES: usize = 256;

/// Strict initial TrueType cmap record and sequential group budgets.
pub(crate) const MAX_TTF_CMAP_RECORDS: usize = 256;
pub(crate) const MAX_TTF_CMAP_GROUPS: usize = 65_536;

/// Independent simple-glyph parser limits, not trusted maxp declarations.
pub(crate) const MAX_TTF_GLYPH_BYTES: usize = 256 * 1024;
pub(crate) const MAX_TTF_GLYPH_POINTS: usize = 16_384;
pub(crate) const MAX_TTF_GLYPH_CONTOURS: usize = 4096;
pub(crate) const MAX_TTF_GLYPH_INSTRUCTIONS: usize = 32_768;

/// Independent composite expansion budgets for one unhinted glyph.
pub(crate) const MAX_TTF_COMPONENT_DEPTH: usize = 16;
pub(crate) const MAX_TTF_COMPONENT_VISITS: usize = 1024;
pub(crate) const MAX_TTF_OUTLINE_SEGMENTS: usize = 100_000;
pub(crate) const MAX_TTF_OUTLINE_WORK: usize = 1_000_000;

/// Maximum expanded original contour points, excluding phantom points.
pub(crate) const MAX_TTF_OUTLINE_POINTS: usize = 65_536;

/// Initial image XObject resource limits, not PDF format maxima.
pub const MAX_PAGE_XOBJECTS: usize = 64;
pub const MAX_IMAGE_DIMENSION: u32 = 8192;
pub const MAX_IMAGE_PIXELS: u64 = 4 * 1024 * 1024;

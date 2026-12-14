// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/model.rs
// Amac: PDF preflight read modelini tanimlar
// Modul - FileType: Model - Rust
// Version: 0.5.0
// Aciklama: Immutable bytes ve syntax envelope metadata
// Bagimli Oldugu Katman: Model

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfHeaderVersion {
    V1(u8),
    V2_0,
}

/// An envelope that passed the strict ingress profile, not a validated PDF.
#[derive(Debug, PartialEq, Eq)]
pub struct PdfEnvelope {
    pub(crate) bytes: Vec<u8>,
    pub(crate) version: PdfHeaderVersion,
    pub(crate) start_xref: usize,
    pub(crate) final_trailer_boundary: usize,
}

impl PdfEnvelope {
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn header_version(&self) -> PdfHeaderVersion {
        self.version
    }

    #[must_use]
    pub fn start_xref(&self) -> usize {
        self.start_xref
    }
}

/// Location information from a classic xref record; not a resolved object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicXrefEntryKind {
    InUse { byte_offset: usize },
    Free { next_free_object: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassicXrefEntry {
    pub object_number: u32,
    pub generation: u16,
    pub kind: ClassicXrefEntryKind,
}

/// The final classic xref section only. No /Prev, /XRefStm, trailer
/// dictionary, encryption, object header, or object graph validation.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicXrefTable {
    pub(crate) entries: Vec<ClassicXrefEntry>,
    pub(crate) trailer_offset: usize,
}

impl ClassicXrefTable {
    /// Entries sorted by object number. Sparse object IDs never size a buffer.
    #[must_use]
    pub fn entries(&self) -> &[ClassicXrefEntry] {
        &self.entries
    }

    #[must_use]
    pub fn trailer_offset(&self) -> usize {
        self.trailer_offset
    }
}

/// A matched indirect object header, not a parsed object or trusted body range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassicObjectHeader {
    pub object_number: u32,
    pub generation: u16,
    pub byte_offset: usize,
    /// First byte after the obj keyword; may be whitespace or a delimiter.
    pub header_end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdfObjectReference {
    pub object_number: u32,
    pub generation: u16,
}

pub type PdfDictionary = std::collections::BTreeMap<Vec<u8>, PdfValue>;

/// Limited direct-value syntax; references are never followed here.
#[derive(Debug, PartialEq, Eq)]
pub enum PdfValue {
    Null,
    Boolean(bool),
    Integer(i64),
    /// Validated decimal token, preserved without binary rounding.
    Real(String),
    Name(Vec<u8>),
    HexString(Vec<u8>),
    /// Decoded literal string bytes; supported in content operands only.
    LiteralString(Vec<u8>),
    Reference(PdfObjectReference),
    Array(Vec<PdfValue>),
    Dictionary(PdfDictionary),
}

/// Metadata from a supported final classic trailer, not a validated PDF.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicTrailer {
    pub size: u64,
    pub root: PdfObjectReference,
    pub dictionary: PdfDictionary,
}

/// Root page-tree metadata only. The declared count is not a traversal result.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicCatalog {
    pub catalog: PdfObjectReference,
    pub pages_root: PdfObjectReference,
    pub declared_page_count: u32,
    pub direct_children: Vec<PdfObjectReference>,
}

/// Validated leaf order and subtree counts within the strict classic profile.
/// Does not establish renderability or validate page content or geometry.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicPageTree {
    pub catalog: PdfObjectReference,
    pub pages_root: PdfObjectReference,
    pub page_count: u32,
    pub pages: Vec<PdfObjectReference>,
}

/// Normalized rectangle in PDF default user-space coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfRectangle {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
}

impl PdfRectangle {
    #[must_use]
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    #[must_use]
    pub fn height(&self) -> f64 {
        self.top - self.bottom
    }
}

/// Resolved page geometry; dimensions account for crop, rotation and UserUnit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClassicPageGeometry {
    pub page: PdfObjectReference,
    pub media_box: PdfRectangle,
    pub crop_box: PdfRectangle,
    pub rotation_degrees: u16,
    pub user_unit: f64,
    pub width_points: f64,
    pub height_points: f64,
}

/// Geometry in the same order as the validated page tree.
#[derive(Debug, PartialEq)]
pub struct ClassicPageLayout {
    pub tree: ClassicPageTree,
    pub pages: Vec<ClassicPageGeometry>,
}

/// Raw bytes borrowed from the original envelope, not decoded instructions.
/// Filters and decode parameters remain inert dictionary metadata.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicContentStream<'a> {
    pub reference: PdfObjectReference,
    pub dictionary: PdfDictionary,
    pub bytes: &'a [u8],
}

/// Raw content streams in Contents array order for one validated page.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicPageContents<'a> {
    pub page: PdfObjectReference,
    pub streams: Vec<ClassicContentStream<'a>>,
}

/// Decoded stream bytes, not validated graphics instructions.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicDecodedStream {
    pub reference: PdfObjectReference,
    pub bytes: Vec<u8>,
}

/// Decoded streams in original Contents order, without implicit concatenation.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicDecodedPage {
    pub page: PdfObjectReference,
    pub streams: Vec<ClassicDecodedStream>,
}

/// Parsed content instruction. Operator is an allow-listed PDF token.
/// Offsets refer to decoded stream bytes, not original file offsets.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicContentInstruction {
    pub stream: PdfObjectReference,
    pub byte_offset: usize,
    pub operator: &'static str,
    pub operands: Vec<PdfValue>,
}

/// Syntax-only instruction list; no graphics state or resources are resolved.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicPageInstructions {
    pub page: PdfObjectReference,
    pub instructions: Vec<ClassicContentInstruction>,
}

/// PDF affine matrix [a b c d e f], in default user space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfAffineMatrix(pub [f64; 6]);

/// Device color components, not color-managed display values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PdfDeviceColor {
    Gray(f64),
    Rgb([f64; 3]),
    Cmyk([f64; 4]),
}

/// Restricted graphics-state parameters; no clip, font or resource state.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassicGraphicsState {
    pub matrix: PdfAffineMatrix,
    pub line_width: f64,
    pub line_cap: u8,
    pub line_join: u8,
    pub miter_limit: f64,
    pub dash_pattern: Vec<f64>,
    pub dash_phase: f64,
    pub fill: PdfDeviceColor,
    pub stroke: PdfDeviceColor,
}

impl Default for ClassicGraphicsState {
    fn default() -> Self {
        Self {
            matrix: PdfAffineMatrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
            line_width: 1.0,
            line_cap: 0,
            line_join: 0,
            miter_limit: 10.0,
            dash_pattern: Vec::new(),
            dash_phase: 0.0,
            fill: PdfDeviceColor::Gray(0.0),
            stroke: PdfDeviceColor::Gray(0.0),
        }
    }
}

/// Final state of a restricted state-only program, with stack diagnostics.
/// Does not imply that a page is renderable.
#[derive(Debug, PartialEq)]
pub struct ClassicPageGraphicsState {
    pub page: PdfObjectReference,
    pub state: ClassicGraphicsState,
    pub maximum_stack_depth: usize,
}

/// Point in the current user space. The paint record carries its transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfPoint {
    pub x: f64,
    pub y: f64,
}

/// Normalized path geometry; rectangle and shorthand curves are expanded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PdfPathSegment {
    Move(PdfPoint),
    Line(PdfPoint),
    Cubic {
        control1: PdfPoint,
        control2: PdfPoint,
        end: PdfPoint,
    },
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfFillRule {
    NonZero,
    EvenOdd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfPaintMode {
    Stroke,
    Fill(PdfFillRule),
    FillStroke(PdfFillRule),
}

/// A single paint instruction, with its original path and state snapshot.
/// Fill implicitly closes open subpaths; stroke preserves their open ends.
#[derive(Debug, PartialEq)]
pub struct ClassicPathPaint {
    pub stream: PdfObjectReference,
    pub byte_offset: usize,
    pub segments: Vec<PdfPathSegment>,
    pub mode: PdfPaintMode,
    pub state: ClassicGraphicsState,
}

/// Ordered vector paint records. No clipping or rasterization is performed.
#[derive(Debug, PartialEq)]
pub struct ClassicVectorPage {
    pub page: PdfObjectReference,
    pub paints: Vec<ClassicPathPaint>,
}

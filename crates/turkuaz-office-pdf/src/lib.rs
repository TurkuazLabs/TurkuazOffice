// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/lib.rs
// Amac: PDF ingress public API sinirini tanimlar
// Modul - FileType: Library - Rust
// Version: 0.5.0
// Aciklama: PDF envelope preflight; parser veya renderer degildir
// Bagimli Oldugu Katman: Service -> Model

mod catalog;
mod cmap;
mod color;
mod config;
mod content_filter;
mod content_instruction;
mod content_stream;
mod dash;
mod direct_value;
mod embedded_font;
mod font_encoding;
mod font_metrics;
mod font_resources;
mod font_unicode;
mod graphics_state;
mod image_xobject;
mod lzw;
mod model;
mod object_header;
mod page_geometry;
mod page_tree;
mod png;
mod predictor;
mod raster;
mod service;
mod stroke;
mod text_layout;
mod trailer;
mod truetype;
mod truetype_cmap;
mod truetype_composite;
mod truetype_face;
mod truetype_glyph;
mod truetype_metrics;
mod truetype_outline;
mod vector_path;
mod viewport;
mod xref;

pub use catalog::{ClassicCatalogError, read_classic_catalog};
pub use cmap::{SimpleToUnicode, ToUnicodeError, parse_simple_to_unicode};
pub use color::{ColorConversionError, PdfRgb8, device_color_to_rgb8};
pub use config::{
    MAX_CLASSIC_XREF_ENTRIES, MAX_CONTENT_DECODE_WORK_BYTES, MAX_CONTENT_FILTERS,
    MAX_CONTENT_INSTRUCTIONS, MAX_CONTENT_OPERAND_BYTES, MAX_CONTENT_OPERAND_NODES,
    MAX_CONTENT_OPERANDS, MAX_CONTENT_STREAM_BYTES, MAX_CURVE_SUBDIVISION_DEPTH,
    MAX_DECODED_CONTENT_BYTES, MAX_DICTIONARY_OBJECT_BYTES, MAX_DIRECT_VALUE_DEPTH,
    MAX_DIRECT_VALUE_NODES, MAX_GRAPHICS_DASH_ENTRIES, MAX_GRAPHICS_NUMBER,
    MAX_GRAPHICS_STATE_DEPTH, MAX_IMAGE_DIMENSION, MAX_IMAGE_PIXELS, MAX_OBJECT_HEADER_BYTES,
    MAX_PAGE_CONTENT_BYTES, MAX_PAGE_CONTENT_STREAMS, MAX_PAGE_COORDINATE, MAX_PAGE_FONT_RESOURCES,
    MAX_PAGE_STREAM_METADATA_BYTES, MAX_PAGE_TREE_DEPTH, MAX_PAGE_USER_UNIT, MAX_PAGE_XOBJECTS,
    MAX_PDF_INPUT_BYTES, MAX_PNG_OUTPUT_BYTES, MAX_RASTER_EDGES, MAX_RASTER_PIXELS,
    MAX_RASTER_WORK, MAX_REAL_TOKEN_BYTES, MAX_TRAILER_DICTIONARY_BYTES, MAX_VECTOR_PAINTS,
    MAX_VECTOR_SEGMENTS, MAX_VIEWPORT_DIMENSION, MAX_VIEWPORT_DPI, MAX_VIEWPORT_PIXELS,
    MAX_VIEWPORT_ZOOM, MIN_VIEWPORT_DPI, MIN_VIEWPORT_ZOOM,
};
pub use content_filter::{ClassicDecodeError, ContentFilterError, decode_classic_page_contents};
pub use content_instruction::{
    ClassicInstructionError, ContentSyntaxError, read_classic_page_instructions,
};
pub use content_stream::{ClassicContentError, read_classic_page_contents};
pub use direct_value::DirectValueError;
pub use embedded_font::{
    EmbeddedTrueTypeError, EmbeddedTrueTypeFont, MappedTrueTypeFont, TrueTypeCodeError,
    read_classic_embedded_truetype, read_classic_mapped_truetype,
};
pub use font_encoding::{FontEncodingError, SimpleFontEncoding, read_simple_font_encoding};
pub use font_metrics::{
    FontMetricsError, SimpleFontMetrics, read_classic_page_font_metrics, read_simple_font_metrics,
};
pub use font_resources::{
    ClassicFontResource, ClassicPageFonts, FontResourceError, read_classic_page_fonts,
};
pub use font_unicode::{
    ClassicUnicodePage, FontUnicodeError, GlyphUnicodeError, SimpleFontUnicode, UnicodePageError,
    glyph_name_to_unicode, read_classic_unicode_page, read_simple_font_unicode,
};
pub use graphics_state::{ClassicGraphicsError, GraphicsStateError, read_classic_graphics_state};
pub use image_xobject::{
    ClassicImage, ImageColorSpace, ImageXObjectError, read_classic_image_xobject,
};
pub use model::{
    ClassicCatalog, ClassicContentInstruction, ClassicContentStream, ClassicDecodedPage,
    ClassicDecodedStream, ClassicGraphicsState, ClassicObjectHeader, ClassicPageContents,
    ClassicPageGeometry, ClassicPageGraphicsState, ClassicPageInstructions, ClassicPageLayout,
    ClassicPageTree, ClassicPathPaint, ClassicTrailer, ClassicVectorPage, ClassicXrefEntry,
    ClassicXrefEntryKind, ClassicXrefTable, PdfAffineMatrix, PdfDeviceColor, PdfDictionary,
    PdfEnvelope, PdfFillRule, PdfHeaderVersion, PdfObjectReference, PdfPaintMode, PdfPathSegment,
    PdfPoint, PdfRectangle, PdfValue,
};
pub use object_header::{ClassicObjectHeaderError, read_classic_object_headers};
pub use page_geometry::PageGeometryError;
pub use page_tree::{ClassicPageTreeError, read_classic_page_layout, read_classic_page_tree};
pub use png::{PngEncodeError, encode_raster_png};
pub use raster::{
    ClassicRasterError, ClassicTextRasterError, ImagePaintError, PdfRasterPage, RasterError,
    TextGlyphRasterError,
    TrueTypeRasterError, rasterize_classic_antialiased_page, rasterize_classic_fill_page,
    rasterize_classic_mixed_page, rasterize_classic_path_page, rasterize_classic_text_page,
    rasterize_truetype_glyph,
};
pub use service::{PdfInputError, read_pdf_envelope};
pub use text_layout::{
    ClassicTextError, ClassicTextPage, PositionedTextGlyph, TextLayoutError, read_classic_text_page,
};
pub use trailer::{ClassicTrailerError, read_classic_trailer};
pub use truetype::{TrueTypeDirectory, TrueTypeError, TrueTypeTable, parse_truetype_directory};
pub use truetype_cmap::{
    TrueTypeCmap, TrueTypeCmapError, TrueTypeCmapFormat, parse_truetype_cmap, read_truetype_cmap,
};
pub use truetype_composite::{
    TrueTypeCompositeError, TrueTypeMeasuredOutline, read_truetype_measured_outline,
    read_truetype_outline,
};
pub use truetype_face::{
    TrueTypeBounds, TrueTypeFace, TrueTypeFaceError, TrueTypeHead, TrueTypeLocationFormat,
    TrueTypeMaxProfile, read_truetype_face,
};
pub use truetype_glyph::{
    TrueTypeGlyphError, TrueTypeGlyphPoint, TrueTypeSimpleGlyph, parse_truetype_simple_glyph,
    read_truetype_simple_glyph,
};
pub use truetype_metrics::{
    TrueTypeHorizontalHeader, TrueTypeHorizontalMetric, TrueTypeHorizontalMetrics,
    TrueTypeMetricsError, parse_truetype_horizontal_metrics, read_truetype_horizontal_metrics,
};
pub use truetype_outline::build_truetype_simple_outline;
pub use vector_path::{ClassicVectorError, VectorPathError, read_classic_vector_page};
pub use viewport::{ClassicViewportError, PdfViewport, ViewportError, read_classic_page_viewport};
pub use xref::{ClassicXrefError, read_classic_xref};

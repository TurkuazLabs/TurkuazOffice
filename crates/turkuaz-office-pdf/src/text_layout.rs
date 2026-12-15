// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/text_layout.rs
// Amac: PDF yatay metin durumunu ve glif konumlarini hesaplar
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Bounded text matrices, line moves and explicit font metrics
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::catalog::DictionaryIndex;
use crate::config::{MAX_PAGE_TEXT_GLYPHS, SIMPLE_FONT_WIDTH_SCALE};
use crate::content_instruction::{ClassicInstructionError, read_classic_page_instructions};
use crate::font_metrics::{FontMetricsError, SimpleFontMetrics, metrics};
use crate::font_resources::{
    ClassicFontResource, ClassicPageFonts, FontResourceError, read_fonts_indexed,
};
use crate::graphics_state::{
    GraphicsStateError, StateMachine, checked, concatenate, number, numbers,
};
use crate::image_xobject::{ImageXObjectError, image_bindings, image_reference};
use crate::model::{
    ClassicContentInstruction, ClassicPathPaint, PdfAffineMatrix, PdfDeviceColor, PdfEnvelope,
    PdfObjectReference, PdfValue,
};
use crate::page_tree::read_tree_indexed;
use crate::vector_path::{ClassicVectorError, VectorMachine, VectorPathError};

const IDENTITY: PdfAffineMatrix = PdfAffineMatrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextLayoutError {
    Graphics(GraphicsStateError),
    Metrics(FontMetricsError),
    InvalidOperand,
    UnknownFont,
    MissingFont,
    NestedText,
    OutsideText,
    UnsupportedInstruction,
    UnsupportedRenderMode,
    GlyphLimit,
    AllocationFailed,
}

impl From<GraphicsStateError> for TextLayoutError {
    fn from(error: GraphicsStateError) -> Self {
        Self::Graphics(error)
    }
}

impl From<FontMetricsError> for TextLayoutError {
    fn from(error: FontMetricsError) -> Self {
        Self::Metrics(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicTextError {
    Instruction(ClassicInstructionError),
    Resources(FontResourceError),
    State {
        stream: PdfObjectReference,
        byte_offset: usize,
        error: TextLayoutError,
    },
    UnclosedText,
    UnbalancedStack,
}

/// One byte code at its actual text origin, not a Unicode character.
/// Matrix maps normalized em-space to default user space (CTM included).
/// Render modes 0..=3 are retained as metadata; no outline is painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionedTextGlyph {
    pub stream: PdfObjectReference,
    pub byte_offset: usize,
    pub font_index: usize,
    pub code: u8,
    pub matrix: PdfAffineMatrix,
    pub advance: f64,
    pub render_mode: u8,
    pub fill: PdfDeviceColor,
    pub stroke: PdfDeviceColor,
}

#[derive(Debug, PartialEq)]
pub struct ClassicTextPage {
    pub page: PdfObjectReference,
    pub font_names: Vec<Vec<u8>>,
    pub glyphs: Vec<PositionedTextGlyph>,
}

#[derive(Clone, Copy)]
struct TextParameters {
    font: Option<usize>,
    size: f64,
    character_spacing: f64,
    word_spacing: f64,
    scaling: f64,
    leading: f64,
    rise: f64,
    render_mode: u8,
}

impl Default for TextParameters {
    fn default() -> Self {
        Self {
            font: None,
            size: 0.0,
            character_spacing: 0.0,
            word_spacing: 0.0,
            scaling: 100.0,
            leading: 0.0,
            rise: 0.0,
            render_mode: 0,
        }
    }
}

struct TextObject {
    matrix: PdfAffineMatrix,
    line: PdfAffineMatrix,
}

impl Default for TextObject {
    fn default() -> Self {
        Self {
            matrix: IDENTITY,
            line: IDENTITY,
        }
    }
}

fn translate(matrix: PdfAffineMatrix, x: f64, y: f64) -> Result<PdfAffineMatrix, TextLayoutError> {
    Ok(concatenate(matrix, [1.0, 0.0, 0.0, 1.0, x, y])?)
}

struct Machine<'a, 'b> {
    index: &'a DictionaryIndex<'b>,
    fonts: &'a [ClassicFontResource],
    metrics: Vec<Option<SimpleFontMetrics>>,
    graphics: StateMachine,
    parameters: TextParameters,
    stack: Vec<TextParameters>,
    object: Option<TextObject>,
    glyphs: Vec<PositionedTextGlyph>,
}

impl<'a, 'b> Machine<'a, 'b> {
    fn new(index: &'a DictionaryIndex<'b>, fonts: &'a [ClassicFontResource]) -> Self {
        Self {
            index,
            fonts,
            metrics: (0..fonts.len()).map(|_| None).collect(),
            graphics: StateMachine::default(),
            parameters: TextParameters::default(),
            stack: Vec::new(),
            object: None,
            glyphs: Vec::new(),
        }
    }

    fn select_font(&mut self, values: &[PdfValue]) -> Result<(), TextLayoutError> {
        let [PdfValue::Name(name), size] = values else {
            return Err(TextLayoutError::InvalidOperand);
        };
        let font_index = self
            .fonts
            .iter()
            .position(|font| font.name == *name)
            .ok_or(TextLayoutError::UnknownFont)?;
        let size = number(size)?;
        // Parse metrics once per resource binding, not once per glyph.
        if self.metrics[font_index].is_none() {
            self.metrics[font_index] = Some(metrics(&self.fonts[font_index], Some(self.index))?);
        }
        self.parameters.font = Some(font_index);
        self.parameters.size = size;
        Ok(())
    }

    fn text_object(&mut self) -> Result<&mut TextObject, TextLayoutError> {
        self.object.as_mut().ok_or(TextLayoutError::OutsideText)
    }

    // @dev-id TO-PDF-TEXT-001
    // A line move uses the line matrix, never the advanced glyph matrix.
    fn move_line(&mut self, x: f64, y: f64) -> Result<(), TextLayoutError> {
        let object = self.text_object()?;
        object.line = translate(object.line, x, y)?;
        object.matrix = object.line;
        Ok(())
    }

    fn next_line(&mut self) -> Result<(), TextLayoutError> {
        self.move_line(0.0, -self.parameters.leading)
    }

    fn adjust(&mut self, value: &PdfValue) -> Result<(), TextLayoutError> {
        let parameters = self.parameters;
        if parameters.font.is_none() {
            return Err(TextLayoutError::MissingFont);
        }
        let adjustment = checked(
            -number(value)? / SIMPLE_FONT_WIDTH_SCALE
                * parameters.size
                * (parameters.scaling / 100.0),
        )?;
        let object = self.text_object()?;
        object.matrix = translate(object.matrix, adjustment, 0.0)?;
        Ok(())
    }

    fn show(
        &mut self,
        instruction: &ClassicContentInstruction,
        value: &PdfValue,
    ) -> Result<(), TextLayoutError> {
        let (PdfValue::LiteralString(bytes) | PdfValue::HexString(bytes)) = value else {
            return Err(TextLayoutError::InvalidOperand);
        };
        let parameters = self.parameters;
        let object = self.object.as_mut().ok_or(TextLayoutError::OutsideText)?;
        let font_index = parameters.font.ok_or(TextLayoutError::MissingFont)?;
        let metrics = self.metrics[font_index]
            .as_ref()
            .ok_or(TextLayoutError::MissingFont)?;
        if bytes.len() > MAX_PAGE_TEXT_GLYPHS - self.glyphs.len() {
            return Err(TextLayoutError::GlyphLimit);
        }
        self.glyphs
            .try_reserve(bytes.len())
            .map_err(|_| TextLayoutError::AllocationFailed)?;
        let state = self.graphics.state();
        let horizontal_size = checked(parameters.size * (parameters.scaling / 100.0))?;
        let em_matrix = [
            horizontal_size,
            0.0,
            0.0,
            parameters.size,
            0.0,
            parameters.rise,
        ];
        for &code in bytes {
            let text_matrix = concatenate(object.matrix, em_matrix)?;
            let matrix = concatenate(state.matrix, text_matrix.0)?;
            let advance = metrics.horizontal_advance(
                code,
                parameters.size,
                parameters.character_spacing,
                parameters.word_spacing,
                parameters.scaling,
            )?;
            self.glyphs.push(PositionedTextGlyph {
                stream: instruction.stream,
                byte_offset: instruction.byte_offset,
                font_index,
                code,
                matrix,
                advance,
                render_mode: parameters.render_mode,
                fill: state.fill,
                stroke: state.stroke,
            });
            object.matrix = translate(object.matrix, advance, 0.0)?;
        }
        Ok(())
    }

    fn show_array(
        &mut self,
        instruction: &ClassicContentInstruction,
    ) -> Result<(), TextLayoutError> {
        let [PdfValue::Array(items)] = instruction.operands.as_slice() else {
            return Err(TextLayoutError::InvalidOperand);
        };
        if self.object.is_none() {
            return Err(TextLayoutError::OutsideText);
        }
        if self.parameters.font.is_none() {
            return Err(TextLayoutError::MissingFont);
        }
        for item in items {
            match item {
                PdfValue::Integer(_) | PdfValue::Real(_) => self.adjust(item)?,
                _ => self.show(instruction, item)?,
            }
        }
        Ok(())
    }

    fn apply(&mut self, instruction: &ClassicContentInstruction) -> Result<(), TextLayoutError> {
        let values = instruction.operands.as_slice();
        match instruction.operator {
            "BT" => {
                if self.object.is_some() {
                    return Err(TextLayoutError::NestedText);
                }
                self.object = Some(TextObject::default());
            }
            "ET" => {
                if self.object.take().is_none() {
                    return Err(TextLayoutError::OutsideText);
                }
            }
            "Tf" => self.select_font(values)?,
            "Tc" => self.parameters.character_spacing = numbers::<1>(values)?[0],
            "Tw" => self.parameters.word_spacing = numbers::<1>(values)?[0],
            "Tz" => self.parameters.scaling = numbers::<1>(values)?[0],
            "TL" => self.parameters.leading = numbers::<1>(values)?[0],
            "Ts" => self.parameters.rise = numbers::<1>(values)?[0],
            "Tr" => {
                let [PdfValue::Integer(mode @ 0..=3)] = values else {
                    return Err(TextLayoutError::UnsupportedRenderMode);
                };
                self.parameters.render_mode =
                    u8::try_from(*mode).map_err(|_| TextLayoutError::UnsupportedRenderMode)?;
            }
            "Tm" => {
                let matrix = PdfAffineMatrix(numbers(values)?);
                let object = self.text_object()?;
                object.matrix = matrix;
                object.line = matrix;
            }
            "Td" | "TD" => {
                let [x, y] = numbers(values)?;
                if instruction.operator == "TD" {
                    self.parameters.leading = -y;
                }
                self.move_line(x, y)?;
            }
            "T*" => self.next_line()?,
            "Tj" | "'" => {
                let [value] = values else {
                    return Err(TextLayoutError::InvalidOperand);
                };
                if instruction.operator == "'" {
                    self.next_line()?;
                }
                self.show(instruction, value)?;
            }
            "\"" => {
                let [word, character, value] = values else {
                    return Err(TextLayoutError::InvalidOperand);
                };
                self.parameters.word_spacing = number(word)?;
                self.parameters.character_spacing = number(character)?;
                self.next_line()?;
                self.show(instruction, value)?;
            }
            "TJ" => self.show_array(instruction)?,
            "q" | "Q" | "cm" => {
                if self.object.is_some() {
                    return Err(TextLayoutError::UnsupportedInstruction);
                }
                self.graphics.apply(instruction)?;
                match instruction.operator {
                    "q" => self.stack.push(self.parameters),
                    "Q" => {
                        self.parameters = self
                            .stack
                            .pop()
                            .ok_or(TextLayoutError::UnsupportedInstruction)?;
                    }
                    _ => {}
                }
            }
            "w" | "J" | "j" | "M" | "d" | "g" | "G" | "rg" | "RG" | "k" | "K" => {
                self.graphics.apply(instruction)?;
            }
            _ => return Err(TextLayoutError::UnsupportedInstruction),
        }
        Ok(())
    }
}

/// Evaluates the text-only classic page profile using explicit simple-font
/// metrics. Text state survives BT/ET and stream boundaries; q/Q restores
/// it outside text objects. Path painting, text clipping, images, composite
/// fonts, Unicode extraction and actual rendering remain unsupported.
///
/// # Errors
/// Returns resource, syntax, text state, numeric or glyph-budget errors.
/// No partial glyph list is returned.
pub fn read_classic_text_page(
    envelope: &PdfEnvelope,
    page_index: usize,
) -> Result<ClassicTextPage, ClassicTextError> {
    read_text_page_with_fonts(envelope, page_index).map(|(page, _, _)| page)
}

pub(crate) fn read_text_page_with_fonts(
    envelope: &PdfEnvelope,
    page_index: usize,
) -> Result<(ClassicTextPage, ClassicPageFonts, DictionaryIndex<'_>), ClassicTextError> {
    let page = read_classic_page_instructions(envelope, page_index)
        .map_err(ClassicTextError::Instruction)?;
    let (tree, index) = read_tree_indexed(envelope)
        .map_err(|error| ClassicTextError::Resources(FontResourceError::Tree(error)))?;
    let fonts =
        read_fonts_indexed(&tree, &index, page_index).map_err(ClassicTextError::Resources)?;
    let mut machine = Machine::new(&index, &fonts.fonts);
    for instruction in &page.instructions {
        machine
            .apply(instruction)
            .map_err(|error| ClassicTextError::State {
                stream: instruction.stream,
                byte_offset: instruction.byte_offset,
                error,
            })?;
    }
    if machine.object.is_some() {
        return Err(ClassicTextError::UnclosedText);
    }
    if !machine.graphics.is_balanced() || !machine.stack.is_empty() {
        return Err(ClassicTextError::UnbalancedStack);
    }
    let glyphs = machine.glyphs;
    let page = ClassicTextPage {
        page: page.page,
        font_names: fonts.fonts.iter().map(|font| font.name.clone()).collect(),
        glyphs,
    };
    Ok((page, fonts, index))
}

#[derive(Clone, Copy)]
pub(crate) enum PagePaint {
    Path(usize),
    Glyph(usize),
    Image(usize),
}

#[derive(Clone, Copy)]
pub(crate) struct PositionedImage {
    pub reference: PdfObjectReference,
    pub stream: PdfObjectReference,
    pub byte_offset: usize,
    pub matrix: PdfAffineMatrix,
}

pub(crate) struct MixedPage<'a> {
    pub layout: ClassicTextPage,
    pub fonts: ClassicPageFonts,
    pub index: DictionaryIndex<'a>,
    pub paths: Vec<ClassicPathPaint>,
    pub images: Vec<PositionedImage>,
    pub order: Vec<PagePaint>,
}

pub(crate) enum MixedPageError {
    Text(ClassicTextError),
    Vector(ClassicVectorError),
    Image {
        stream: PdfObjectReference,
        byte_offset: usize,
        error: ImageXObjectError,
    },
}

// @dev-id TO-PDF-MIXED-001
// @purpose Dispatch one instruction sequence to the existing state machines.
// @reason Source order cannot be reconstructed by independently sorting
// glyph and path offsets, especially across repeated content streams.
// @contract State commands reach both machines; construction objects never overlap.
pub(crate) fn read_mixed_page(
    envelope: &PdfEnvelope,
    page_index: usize,
) -> Result<MixedPage<'_>, MixedPageError> {
    let page = read_classic_page_instructions(envelope, page_index)
        .map_err(|error| MixedPageError::Text(ClassicTextError::Instruction(error)))?;
    let (tree, index) = read_tree_indexed(envelope).map_err(|error| {
        MixedPageError::Text(ClassicTextError::Resources(FontResourceError::Tree(error)))
    })?;
    let fonts = read_fonts_indexed(&tree, &index, page_index)
        .map_err(|error| MixedPageError::Text(ClassicTextError::Resources(error)))?;
    let mut text = Machine::new(&index, &fonts.fonts);
    let mut vector = VectorMachine::default();
    let mut order = Vec::new();
    let mut images = Vec::new();
    let mut bindings = None;
    for instruction in &page.instructions {
        let text_error = |error| {
            MixedPageError::Text(ClassicTextError::State {
                stream: instruction.stream,
                byte_offset: instruction.byte_offset,
                error,
            })
        };
        let vector_error = |error| {
            MixedPageError::Vector(ClassicVectorError::Path {
                stream: instruction.stream,
                byte_offset: instruction.byte_offset,
                error,
            })
        };
        let glyph_start = text.glyphs.len();
        let path_start = vector.paint_count();
        match instruction.operator {
            "Do" => {
                if text.object.is_some() {
                    return Err(text_error(TextLayoutError::UnsupportedInstruction));
                }
                if vector.has_path() {
                    return Err(vector_error(VectorPathError::StateInsidePath));
                }
                let [PdfValue::Name(name)] = instruction.operands.as_slice() else {
                    return Err(text_error(TextLayoutError::InvalidOperand));
                };
                let image_error = |error| MixedPageError::Image {
                    stream: instruction.stream,
                    byte_offset: instruction.byte_offset,
                    error,
                };
                if bindings.is_none() {
                    bindings = Some(image_bindings(&index, page.page).map_err(image_error)?);
                }
                let reference = image_reference(
                    bindings
                        .as_ref()
                        .ok_or_else(|| image_error(ImageXObjectError::MissingImage))?,
                    name,
                )
                .map_err(image_error)?;
                images
                    .try_reserve(1)
                    .map_err(|_| text_error(TextLayoutError::AllocationFailed))?;
                order
                    .try_reserve(1)
                    .map_err(|_| text_error(TextLayoutError::AllocationFailed))?;
                order.push(PagePaint::Image(images.len()));
                images.push(PositionedImage {
                    reference,
                    stream: instruction.stream,
                    byte_offset: instruction.byte_offset,
                    matrix: text.graphics.state().matrix,
                });
            }
            "m" | "l" | "c" | "v" | "y" | "re" | "h" | "S" | "s" | "f" | "F" | "f*" | "B"
            | "B*" | "b" | "b*" | "n" | "W" | "W*" => {
                if text.object.is_some() {
                    return Err(text_error(TextLayoutError::UnsupportedInstruction));
                }
                vector.apply(instruction).map_err(vector_error)?;
            }
            "BT" | "ET" | "Tf" | "Tc" | "Tw" | "Tz" | "TL" | "Ts" | "Tr" | "Tm" | "Td" | "TD"
            | "T*" | "Tj" | "'" | "\"" | "TJ" => {
                if vector.has_path() {
                    return Err(vector_error(VectorPathError::StateInsidePath));
                }
                text.apply(instruction).map_err(text_error)?;
            }
            _ => {
                // The text machine rejects unknown operators and q/Q/cm
                // inside BT/ET. The vector machine rejects state changes
                // inside a path. Both retain identical graphics state.
                vector.apply(instruction).map_err(vector_error)?;
                text.apply(instruction).map_err(text_error)?;
            }
        }
        let glyph_end = text.glyphs.len();
        let path_end = vector.paint_count();
        order
            .try_reserve(glyph_end - glyph_start + path_end - path_start)
            .map_err(|_| text_error(TextLayoutError::AllocationFailed))?;
        order.extend((glyph_start..glyph_end).map(PagePaint::Glyph));
        order.extend((path_start..path_end).map(PagePaint::Path));
    }
    if text.object.is_some() {
        return Err(MixedPageError::Text(ClassicTextError::UnclosedText));
    }
    if !text.graphics.is_balanced() || !text.stack.is_empty() {
        return Err(MixedPageError::Text(ClassicTextError::UnbalancedStack));
    }
    let paths = vector.finish().map_err(MixedPageError::Vector)?;
    let layout = ClassicTextPage {
        page: page.page,
        font_names: fonts.fonts.iter().map(|font| font.name.clone()).collect(),
        glyphs: text.glyphs,
    };
    Ok(MixedPage {
        layout,
        fonts,
        index,
        paths,
        images,
        order,
    })
}

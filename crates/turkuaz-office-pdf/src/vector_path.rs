// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/vector_path.rs
// Amac: PDF vektor yollarini sirali boyama kayitlarina donusturur
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Bounded path construction, explicit fill/stroke and state snapshots
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{MAX_VECTOR_PAINTS, MAX_VECTOR_SEGMENTS};
use crate::content_instruction::{ClassicInstructionError, read_classic_page_instructions};
use crate::graphics_state::{GraphicsStateError, StateMachine, checked, numbers};
use crate::model::{
    ClassicContentInstruction, ClassicPathPaint, ClassicVectorPage, PdfEnvelope, PdfFillRule,
    PdfObjectReference, PdfPaintMode, PdfPathSegment, PdfPoint,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorPathError {
    State(GraphicsStateError),
    MissingCurrentPoint,
    StateInsidePath,
    SegmentLimit,
    PaintLimit,
    UnsupportedClipping,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicVectorError {
    Instruction(ClassicInstructionError),
    Path {
        stream: PdfObjectReference,
        byte_offset: usize,
        error: VectorPathError,
    },
    IncompletePath,
    UnbalancedStack,
}

impl From<GraphicsStateError> for VectorPathError {
    fn from(error: GraphicsStateError) -> Self {
        Self::State(error)
    }
}

fn point(x: f64, y: f64) -> PdfPoint {
    PdfPoint { x, y }
}

#[derive(Default)]
struct Path {
    segments: Vec<PdfPathSegment>,
    current: Option<PdfPoint>,
    start: Option<PdfPoint>,
    closed: bool,
}

#[derive(Default)]
pub(crate) struct VectorMachine {
    graphics: StateMachine,
    path: Path,
    paints: Vec<ClassicPathPaint>,
    segment_count: usize,
}

impl VectorMachine {
    pub(crate) fn has_path(&self) -> bool {
        !self.path.segments.is_empty()
    }

    pub(crate) fn paint_count(&self) -> usize {
        self.paints.len()
    }

    pub(crate) fn finish(self) -> Result<Vec<ClassicPathPaint>, ClassicVectorError> {
        if self.has_path() {
            return Err(ClassicVectorError::IncompletePath);
        }
        if !self.graphics.is_balanced() {
            return Err(ClassicVectorError::UnbalancedStack);
        }
        Ok(self.paints)
    }

    // @dev-id TO-PDF-VECTOR-001
    // Charge all constructed segments, even paths later discarded with n.
    fn push(&mut self, segment: PdfPathSegment) -> Result<(), VectorPathError> {
        if self.segment_count >= MAX_VECTOR_SEGMENTS {
            return Err(VectorPathError::SegmentLimit);
        }
        self.segment_count += 1;
        self.path.segments.push(segment);
        Ok(())
    }

    fn move_to(&mut self, target: PdfPoint) -> Result<(), VectorPathError> {
        self.push(PdfPathSegment::Move(target))?;
        self.path.current = Some(target);
        self.path.start = Some(target);
        self.path.closed = false;
        Ok(())
    }

    fn current(&self) -> Result<PdfPoint, VectorPathError> {
        self.path
            .current
            .ok_or(VectorPathError::MissingCurrentPoint)
    }

    fn begin_continuation(&mut self) -> Result<(), VectorPathError> {
        let current = self.current()?;
        if self.path.closed {
            self.move_to(current)?;
        }
        Ok(())
    }

    fn line_to(&mut self, end: PdfPoint) -> Result<(), VectorPathError> {
        self.begin_continuation()?;
        self.push(PdfPathSegment::Line(end))?;
        self.path.current = Some(end);
        Ok(())
    }

    fn cubic_to(
        &mut self,
        control1: PdfPoint,
        control2: PdfPoint,
        end: PdfPoint,
    ) -> Result<(), VectorPathError> {
        self.begin_continuation()?;
        self.push(PdfPathSegment::Cubic {
            control1,
            control2,
            end,
        })?;
        self.path.current = Some(end);
        Ok(())
    }

    fn close(&mut self) -> Result<(), VectorPathError> {
        let start = self
            .path
            .start
            .ok_or(VectorPathError::MissingCurrentPoint)?;
        if !self.path.closed {
            self.push(PdfPathSegment::Close)?;
            self.path.current = Some(start);
            self.path.closed = true;
        }
        Ok(())
    }

    fn paint(
        &mut self,
        instruction: &ClassicContentInstruction,
        mode: PdfPaintMode,
        close: bool,
    ) -> Result<(), VectorPathError> {
        // Painting an empty path is a no-op in this profile.
        if self.path.segments.is_empty() {
            return Ok(());
        }
        if close {
            self.close()?;
        }
        if self.paints.len() >= MAX_VECTOR_PAINTS {
            return Err(VectorPathError::PaintLimit);
        }
        let path = std::mem::take(&mut self.path);
        self.paints.push(ClassicPathPaint {
            stream: instruction.stream,
            byte_offset: instruction.byte_offset,
            segments: path.segments,
            mode,
            state: self.graphics.snapshot(),
        });
        Ok(())
    }

    pub(crate) fn apply(
        &mut self,
        instruction: &ClassicContentInstruction,
    ) -> Result<(), VectorPathError> {
        use PdfFillRule::{EvenOdd, NonZero};
        use PdfPaintMode::{Fill, FillStroke, Stroke};

        let values = &instruction.operands;
        match instruction.operator {
            "m" => {
                let [x, y] = numbers(values)?;
                self.move_to(point(x, y))?;
            }
            "l" => {
                let [x, y] = numbers(values)?;
                self.line_to(point(x, y))?;
            }
            "c" => {
                let [x1, y1, x2, y2, x3, y3] = numbers(values)?;
                self.cubic_to(point(x1, y1), point(x2, y2), point(x3, y3))?;
            }
            "v" => {
                let [x2, y2, x3, y3] = numbers(values)?;
                self.cubic_to(self.current()?, point(x2, y2), point(x3, y3))?;
            }
            "y" => {
                let [x1, y1, x3, y3] = numbers(values)?;
                let end = point(x3, y3);
                self.cubic_to(point(x1, y1), end, end)?;
            }
            "re" => {
                let [x, y, width, height] = numbers(values)?;
                let right = checked(x + width)?;
                let top = checked(y + height)?;
                self.move_to(point(x, y))?;
                self.line_to(point(right, y))?;
                self.line_to(point(right, top))?;
                self.line_to(point(x, top))?;
                self.close()?;
            }
            "h" => self.close()?,
            "S" => self.paint(instruction, Stroke, false)?,
            "s" => self.paint(instruction, Stroke, true)?,
            "f" | "F" => self.paint(instruction, Fill(NonZero), false)?,
            "f*" => self.paint(instruction, Fill(EvenOdd), false)?,
            "B" => self.paint(instruction, FillStroke(NonZero), false)?,
            "B*" => self.paint(instruction, FillStroke(EvenOdd), false)?,
            "b" => self.paint(instruction, FillStroke(NonZero), true)?,
            "b*" => self.paint(instruction, FillStroke(EvenOdd), true)?,
            "n" => self.path = Path::default(),
            "W" | "W*" => return Err(VectorPathError::UnsupportedClipping),
            _ => {
                // A path object may not interleave graphics-state commands.
                // Preserve a single CTM for each path, including its stroke.
                if !self.path.segments.is_empty() {
                    return Err(VectorPathError::StateInsidePath);
                }
                self.graphics.apply(instruction)?;
            }
        }
        Ok(())
    }
}

/// Builds bounded vector paint records in original content order.
/// Coordinates remain in user space with a state/CTM snapshot per paint.
/// Clipping, text, images, resources and rasterization are unsupported.
///
/// # Errors
/// Rejects unsupported instructions, invalid path/state transitions,
/// numeric or resource-limit violations and incomplete final paths/stacks.
pub fn read_classic_vector_page(
    envelope: &PdfEnvelope,
    page_index: usize,
) -> Result<ClassicVectorPage, ClassicVectorError> {
    let page = read_classic_page_instructions(envelope, page_index)
        .map_err(ClassicVectorError::Instruction)?;
    let mut machine = VectorMachine::default();
    for instruction in &page.instructions {
        machine
            .apply(instruction)
            .map_err(|error| ClassicVectorError::Path {
                stream: instruction.stream,
                byte_offset: instruction.byte_offset,
                error,
            })?;
    }
    Ok(ClassicVectorPage {
        page: page.page,
        paints: machine.finish()?,
    })
}

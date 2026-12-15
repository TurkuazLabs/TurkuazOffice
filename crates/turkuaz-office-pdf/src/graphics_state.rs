// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/graphics_state.rs
// Amac: PDF grafik durum komutlarini sinirli olarak degerlendirir
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: State-only program; bounded stack and affine composition
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{MAX_GRAPHICS_DASH_ENTRIES, MAX_GRAPHICS_NUMBER, MAX_GRAPHICS_STATE_DEPTH};
use crate::content_instruction::{ClassicInstructionError, read_classic_page_instructions};
use crate::model::{
    ClassicContentInstruction, ClassicGraphicsState, ClassicPageGraphicsState, PdfAffineMatrix,
    PdfDeviceColor, PdfEnvelope, PdfObjectReference, PdfValue,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicsStateError {
    UnsupportedInstruction,
    InvalidOperand,
    NumericLimit,
    StackUnderflow,
    StackLimit,
    UnbalancedStack,
    DashLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicGraphicsError {
    Instruction(ClassicInstructionError),
    State {
        stream: PdfObjectReference,
        byte_offset: usize,
        error: GraphicsStateError,
    },
    UnbalancedStack,
}

pub(crate) fn checked(value: f64) -> Result<f64, GraphicsStateError> {
    if value.is_finite() && value.abs() <= MAX_GRAPHICS_NUMBER {
        Ok(value)
    } else {
        Err(GraphicsStateError::NumericLimit)
    }
}

pub(crate) fn number(value: &PdfValue) -> Result<f64, GraphicsStateError> {
    let value = match value {
        PdfValue::Integer(value) => {
            // All accepted integers fit i32 and convert exactly to f64.
            f64::from(i32::try_from(*value).map_err(|_| GraphicsStateError::NumericLimit)?)
        }
        PdfValue::Real(value) => value
            .parse::<f64>()
            .map_err(|_| GraphicsStateError::InvalidOperand)?,
        _ => return Err(GraphicsStateError::InvalidOperand),
    };
    checked(value)
}

pub(crate) fn numbers<const N: usize>(values: &[PdfValue]) -> Result<[f64; N], GraphicsStateError> {
    if values.len() != N {
        return Err(GraphicsStateError::InvalidOperand);
    }
    let mut result = [0.0; N];
    for (target, source) in result.iter_mut().zip(values) {
        *target = number(source)?;
    }
    Ok(result)
}

fn nonnegative(value: f64) -> Result<f64, GraphicsStateError> {
    if value < 0.0 {
        Err(GraphicsStateError::InvalidOperand)
    } else {
        Ok(value)
    }
}

fn color<const N: usize>(values: &[PdfValue]) -> Result<[f64; N], GraphicsStateError> {
    let values = numbers::<N>(values)?;
    // Device color values outside the nominal range are clipped.
    Ok(values.map(|value| value.clamp(0.0, 1.0)))
}

fn small_integer(values: &[PdfValue]) -> Result<u8, GraphicsStateError> {
    match values {
        [PdfValue::Integer(value @ 0..=2)] => {
            u8::try_from(*value).map_err(|_| GraphicsStateError::InvalidOperand)
        }
        _ => Err(GraphicsStateError::InvalidOperand),
    }
}

// @dev-id TO-PDF-STATE-001
// PDF cm prepends a user-space transform. With column-vector notation
// this is current * incoming. Bound every resulting coefficient.
pub(crate) fn concatenate(
    current: PdfAffineMatrix,
    incoming: [f64; 6],
) -> Result<PdfAffineMatrix, GraphicsStateError> {
    let [a, b, c, d, e, f] = current.0;
    let [u, v, w, x, y, z] = incoming;
    let result = [
        a * u + c * v,
        b * u + d * v,
        a * w + c * x,
        b * w + d * x,
        a * y + c * z + e,
        b * y + d * z + f,
    ];
    for value in result {
        checked(value)?;
    }
    Ok(PdfAffineMatrix(result))
}

fn dash(state: &mut ClassicGraphicsState, values: &[PdfValue]) -> Result<(), GraphicsStateError> {
    let [PdfValue::Array(items), phase] = values else {
        return Err(GraphicsStateError::InvalidOperand);
    };
    if items.len() > MAX_GRAPHICS_DASH_ENTRIES {
        return Err(GraphicsStateError::DashLimit);
    }
    let pattern = items
        .iter()
        .map(|value| nonnegative(number(value)?))
        .collect::<Result<Vec<_>, _>>()?;
    if !pattern.is_empty() && pattern.iter().all(|&value| value == 0.0) {
        return Err(GraphicsStateError::InvalidOperand);
    }
    checked(pattern.iter().sum())?;
    let phase = nonnegative(number(phase)?)?;
    state.dash_pattern = pattern;
    state.dash_phase = phase;
    Ok(())
}

#[derive(Default)]
pub(crate) struct StateMachine {
    state: ClassicGraphicsState,
    stack: Vec<ClassicGraphicsState>,
    maximum_depth: usize,
}

impl StateMachine {
    pub(crate) fn state(&self) -> &ClassicGraphicsState {
        &self.state
    }

    pub(crate) fn snapshot(&self) -> ClassicGraphicsState {
        self.state.clone()
    }

    pub(crate) fn is_balanced(&self) -> bool {
        self.stack.is_empty()
    }

    pub(crate) fn apply(
        &mut self,
        instruction: &ClassicContentInstruction,
    ) -> Result<(), GraphicsStateError> {
        let values = instruction.operands.as_slice();
        match instruction.operator {
            "q" if values.is_empty() => {
                if self.stack.len() >= MAX_GRAPHICS_STATE_DEPTH {
                    return Err(GraphicsStateError::StackLimit);
                }
                self.stack.push(self.state.clone());
                self.maximum_depth = self.maximum_depth.max(self.stack.len());
            }
            "Q" if values.is_empty() => {
                self.state = self.stack.pop().ok_or(GraphicsStateError::StackUnderflow)?;
            }
            "cm" => self.state.matrix = concatenate(self.state.matrix, numbers(values)?)?,
            "w" => self.state.line_width = nonnegative(numbers::<1>(values)?[0])?,
            "J" => self.state.line_cap = small_integer(values)?,
            "j" => self.state.line_join = small_integer(values)?,
            "M" => {
                let value = numbers::<1>(values)?[0];
                if value < 1.0 {
                    return Err(GraphicsStateError::InvalidOperand);
                }
                self.state.miter_limit = value;
            }
            "d" => dash(&mut self.state, values)?,
            "g" => self.state.fill = PdfDeviceColor::Gray(color::<1>(values)?[0]),
            "G" => self.state.stroke = PdfDeviceColor::Gray(color::<1>(values)?[0]),
            "rg" => self.state.fill = PdfDeviceColor::Rgb(color(values)?),
            "RG" => self.state.stroke = PdfDeviceColor::Rgb(color(values)?),
            "k" => self.state.fill = PdfDeviceColor::Cmyk(color(values)?),
            "K" => self.state.stroke = PdfDeviceColor::Cmyk(color(values)?),
            _ => return Err(GraphicsStateError::UnsupportedInstruction),
        }
        Ok(())
    }
}

/// Evaluates only graphics-state commands in a selected classic page.
/// The initial matrix is identity, not the device/page rotation transform.
/// State carries across streams. Path, text, clipping, images, resources and
/// all other instructions are explicitly unsupported in this initial API.
///
/// # Errors
/// Rejects unsupported instructions, invalid values, excessive matrix
/// coefficients, stack over/underflow and an unbalanced final stack.
pub fn read_classic_graphics_state(
    envelope: &PdfEnvelope,
    page_index: usize,
) -> Result<ClassicPageGraphicsState, ClassicGraphicsError> {
    let page = read_classic_page_instructions(envelope, page_index)
        .map_err(ClassicGraphicsError::Instruction)?;
    let mut machine = StateMachine::default();
    for instruction in &page.instructions {
        machine
            .apply(instruction)
            .map_err(|error| ClassicGraphicsError::State {
                stream: instruction.stream,
                byte_offset: instruction.byte_offset,
                error,
            })?;
    }
    if !machine.stack.is_empty() {
        return Err(ClassicGraphicsError::UnbalancedStack);
    }
    Ok(ClassicPageGraphicsState {
        page: page.page,
        state: machine.state,
        maximum_stack_depth: machine.maximum_depth,
    })
}

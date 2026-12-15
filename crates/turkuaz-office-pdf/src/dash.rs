// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/dash.rs
// Amac: Dogrusal alt yollari sinirli kesikli cizgi parcalarina ayirir
// Modul - FileType: Service - Rust
// Version: 0.2.0
// Aciklama: Positive dash arrays, phase and closed-seam continuity
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{DASH_STEP_WORK, MAX_DASH_STEPS, MAX_VECTOR_SEGMENTS};
use crate::model::{ClassicPathPaint, PdfPathSegment, PdfPoint};
use crate::raster::RasterError;

struct Cursor<'a> {
    pattern: &'a [f64],
    count: usize,
    index: usize,
    remaining: f64,
}

impl<'a> Cursor<'a> {
    fn new(pattern: &'a [f64], phase: f64) -> Result<Self, RasterError> {
        if pattern.is_empty()
            || !pattern.iter().all(|v| v.is_finite() && *v > 0.0)
            || !phase.is_finite()
            || phase < 0.0
        {
            return Err(RasterError::UnsupportedStroke);
        }
        let odd = !pattern.len().is_multiple_of(2);
        let count = if odd {
            pattern.len() * 2
        } else {
            pattern.len()
        };
        let sum: f64 = pattern.iter().sum();
        let period = if odd { sum * 2.0 } else { sum };
        if !period.is_finite() || period <= 0.0 {
            return Err(RasterError::UnsupportedStroke);
        }
        let mut offset = phase % period;
        // Bound phase reduction by one full effective pattern period.
        for index in 0..count {
            let entry = pattern[index % pattern.len()];
            if offset < entry {
                return Ok(Self {
                    pattern,
                    count,
                    index,
                    remaining: entry - offset,
                });
            }
            offset -= entry;
        }
        Err(RasterError::DashPrecision)
    }

    fn on(&self) -> bool {
        self.index.is_multiple_of(2)
    }

    fn advance(&mut self) {
        self.index = (self.index + 1) % self.count;
        self.remaining = self.pattern[self.index % self.pattern.len()];
    }
}

fn interpolate(a: PdfPoint, b: PdfPoint, position: f64, length: f64) -> PdfPoint {
    if position == 0.0 {
        return a;
    }
    if position == length {
        return b;
    }
    let t = position / length;
    PdfPoint {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
    }
}

fn push(segments: &mut Vec<PdfPathSegment>, segment: PdfPathSegment) -> Result<(), RasterError> {
    if segments.len() >= MAX_VECTOR_SEGMENTS {
        return Err(RasterError::DashLimit);
    }
    segments.push(segment);
    Ok(())
}

struct Splitter<'a> {
    pattern: &'a [f64],
    phase: f64,
    cursor: Cursor<'a>,
    current: Option<PdfPoint>,
    start: Option<PdfPoint>,
    subpath_offset: usize,
    starts_on: bool,
    ends_on: bool,
    active: bool,
    steps: usize,
    segments: Vec<PdfPathSegment>,
}

impl Splitter<'_> {
    // @dev-id TO-PDF-DASH-001
    // Preserve an active dash over vertices so the stroke engine applies
    // joins, not extra caps. Reset phase at every original Move.
    fn line(
        &mut self,
        end: PdfPoint,
        charge: &mut impl FnMut(u64) -> Result<(), RasterError>,
    ) -> Result<(), RasterError> {
        let start = self.current.ok_or(RasterError::InvalidPath)?;
        let length = (end.x - start.x).hypot(end.y - start.y);
        if length == 0.0 || !length.is_finite() {
            return Err(RasterError::UnsupportedStroke);
        }
        let mut position = 0.0;
        while position < length {
            if self.steps >= MAX_DASH_STEPS {
                return Err(RasterError::DashLimit);
            }
            self.steps += 1;
            charge(DASH_STEP_WORK)?;
            let left = length - position;
            let boundary = self.cursor.remaining <= left;
            let amount = self.cursor.remaining.min(left);
            let next = if amount == left {
                length
            } else {
                position + amount
            };
            if next <= position || next > length {
                return Err(RasterError::DashPrecision);
            }
            self.ends_on = self.cursor.on();
            if self.ends_on {
                let a = interpolate(start, end, position, length);
                let b = interpolate(start, end, next, length);
                if a == b {
                    return Err(RasterError::DashPrecision);
                }
                if !self.active {
                    push(&mut self.segments, PdfPathSegment::Move(a))?;
                }
                push(&mut self.segments, PdfPathSegment::Line(b))?;
                self.active = true;
            }
            if boundary {
                self.cursor.advance();
                self.active = false;
            } else {
                let remaining = self.cursor.remaining - amount;
                if remaining <= 0.0 || remaining == self.cursor.remaining {
                    return Err(RasterError::DashPrecision);
                }
                self.cursor.remaining = remaining;
            }
            position = next;
        }
        self.current = Some(end);
        Ok(())
    }

    // @dev-id TO-PDF-DASH-002
    // At a closed seam, merge the two painted runs if both touch the
    // original start. A wholly painted loop remains a closed subpath,
    // so it has a join instead of two caps. Do not merge through a gap.
    fn close(
        &mut self,
        charge: &mut impl FnMut(u64) -> Result<(), RasterError>,
    ) -> Result<(), RasterError> {
        let start = self.start.ok_or(RasterError::InvalidPath)?;
        let current = self.current.ok_or(RasterError::InvalidPath)?;
        if current != start {
            self.line(start, charge)?;
        }
        if self.starts_on && self.ends_on {
            let runs = &mut self.segments[self.subpath_offset..];
            charge(u64::try_from(runs.len()).map_err(|_| RasterError::WorkLimit)? * 2)?;
            if runs.first() != Some(&PdfPathSegment::Move(start))
                || runs.last() != Some(&PdfPathSegment::Line(start))
            {
                return Err(RasterError::DashPrecision);
            }
            let last_move = runs
                .iter()
                .rposition(|segment| matches!(segment, PdfPathSegment::Move(_)))
                .ok_or(RasterError::InvalidPath)?;
            if last_move == 0 {
                push(&mut self.segments, PdfPathSegment::Close)?;
            } else {
                let last_len = runs.len() - last_move;
                runs.rotate_right(last_len);
                let _ = self.segments.remove(self.subpath_offset + last_len);
            }
        }
        self.current = None;
        self.start = None;
        self.active = false;
        self.starts_on = false;
        self.ends_on = false;
        Ok(())
    }
}

/// Returns normalized straight, positive-entry dash runs with closed
/// seam continuity. Zero entries (dot patterns) and curves are rejected.
pub(crate) fn split_linear_dashes(
    paint: &ClassicPathPaint,
    mut charge: impl FnMut(u64) -> Result<(), RasterError>,
) -> Result<Vec<PdfPathSegment>, RasterError> {
    let pattern = paint.state.dash_pattern.as_slice();
    let phase = paint.state.dash_phase;
    let mut splitter = Splitter {
        pattern,
        phase,
        cursor: Cursor::new(pattern, phase)?,
        current: None,
        start: None,
        subpath_offset: 0,
        starts_on: false,
        ends_on: false,
        active: false,
        steps: 0,
        segments: Vec::new(),
    };
    for segment in &paint.segments {
        match *segment {
            PdfPathSegment::Move(point) => {
                splitter.cursor = Cursor::new(splitter.pattern, splitter.phase)?;
                splitter.current = Some(point);
                splitter.start = Some(point);
                splitter.subpath_offset = splitter.segments.len();
                splitter.starts_on = splitter.cursor.on();
                splitter.ends_on = false;
                splitter.active = false;
            }
            PdfPathSegment::Line(point) => splitter.line(point, &mut charge)?,
            PdfPathSegment::Close => splitter.close(&mut charge)?,
            PdfPathSegment::Cubic { .. } => return Err(RasterError::UnsupportedCurve),
        }
    }
    Ok(splitter.segments)
}

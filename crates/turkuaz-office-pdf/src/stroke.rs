// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/stroke.rs
// Amac: Duz cizgi konturlarini doldurulabilir kontur parcalarina donusturur
// Modul - FileType: Service - Rust
// Version: 0.2.0
// Aciklama: Solid linear strokes; bounded round, square and bevel/miter outlines
// Bagimli Oldugu Katman: Service -> Model

use std::f64::consts::{PI, TAU};

use crate::config::{CURVE_FLATNESS_PIXELS, MAX_ROUND_STROKE_SEGMENTS};
use crate::model::{ClassicPathPaint, PdfPathSegment, PdfPoint};
use crate::raster::RasterError;

fn add(a: PdfPoint, b: PdfPoint) -> PdfPoint {
    PdfPoint {
        x: a.x + b.x,
        y: a.y + b.y,
    }
}

fn sub(a: PdfPoint, b: PdfPoint) -> PdfPoint {
    PdfPoint {
        x: a.x - b.x,
        y: a.y - b.y,
    }
}

fn scale(a: PdfPoint, factor: f64) -> PdfPoint {
    PdfPoint {
        x: a.x * factor,
        y: a.y * factor,
    }
}

fn direction(a: PdfPoint, b: PdfPoint) -> Result<PdfPoint, RasterError> {
    let delta = sub(b, a);
    let length = delta.x.hypot(delta.y);
    if length == 0.0 || !length.is_finite() {
        return Err(RasterError::UnsupportedStroke);
    }
    Ok(PdfPoint {
        x: delta.x / length,
        y: delta.y / length,
    })
}

fn normal(t: PdfPoint, radius: f64) -> PdfPoint {
    PdfPoint {
        x: -t.y * radius,
        y: t.x * radius,
    }
}

// @dev-id TO-PDF-STROKE-001
// All component polygons have consistent positive winding in user space.
// Their nonzero union is the stroke; CTM is applied to the outline later.
fn join(
    vertex: PdfPoint,
    incoming: PdfPoint,
    outgoing: PdfPoint,
    radius: f64,
    miter_limit: Option<f64>,
    emit: &mut impl FnMut(&[PdfPoint]) -> Result<(), RasterError>,
) -> Result<(), RasterError> {
    let cross = incoming.x * outgoing.y - incoming.y * outgoing.x;
    if cross == 0.0 {
        return Ok(());
    }
    let side = if cross > 0.0 { -1.0 } else { 1.0 };
    let a = normal(incoming, radius * side);
    let b = normal(outgoing, radius * side);
    let mut tip = vertex;
    if let Some(limit) = miter_limit {
        let denominator = 1.0 + incoming.x * outgoing.x + incoming.y * outgoing.y;
        if denominator > 0.0 {
            let offset = scale(add(a, b), 1.0 / denominator);
            if offset.x.hypot(offset.y) <= radius * limit {
                tip = add(vertex, offset);
            }
        }
    }
    let mut polygon = [vertex, add(vertex, a), tip, add(vertex, b)];
    // Bevel uses a triangle; repeat the last outer corner, not the center.
    if tip == vertex {
        polygon[2] = polygon[3];
    }
    if cross < 0.0 {
        polygon.reverse();
    }
    emit(&polygon)
}

// @dev-id TO-PDF-STROKE-002
// A round cap/join is the union of the segment strips and a disk.
// Approximate the disk in user space, using a conservative device-space
// radius bound. For n sides, sagitta <= radius * (PI / n)^2 / 2.
fn round_disk(
    center: PdfPoint,
    radius: f64,
    device_scale: f64,
    emit: &mut impl FnMut(&[PdfPoint]) -> Result<(), RasterError>,
) -> Result<(), RasterError> {
    let device_radius = radius * device_scale;
    let mut count = 8u32;
    loop {
        let half_angle = PI / f64::from(count);
        if device_radius * half_angle * half_angle / 2.0 <= CURVE_FLATNESS_PIXELS {
            break;
        }
        if count >= MAX_ROUND_STROKE_SEGMENTS {
            return Err(RasterError::RoundSubdivisionLimit);
        }
        count *= 2;
    }
    let capacity = usize::try_from(count).map_err(|_| RasterError::AllocationLimit)?;
    let mut polygon = Vec::new();
    polygon
        .try_reserve_exact(capacity)
        .map_err(|_| RasterError::AllocationFailed)?;
    for index in 0..count {
        let angle = TAU * f64::from(index) / f64::from(count);
        let (sin, cos) = angle.sin_cos();
        polygon.push(PdfPoint {
            x: center.x + radius * cos,
            y: center.y + radius * sin,
        });
    }
    emit(&polygon)
}

fn subpath(
    points: &mut Vec<PdfPoint>,
    closed: bool,
    paint: &ClassicPathPaint,
    device_scale: f64,
    emit: &mut impl FnMut(&[PdfPoint]) -> Result<(), RasterError>,
) -> Result<(), RasterError> {
    if closed && points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    if points.len() < 2 {
        points.clear();
        return Ok(());
    }
    let radius = paint.state.line_width / 2.0;
    let count = if closed {
        points.len()
    } else {
        points.len() - 1
    };
    let mut directions = Vec::new();
    directions
        .try_reserve_exact(count)
        .map_err(|_| RasterError::AllocationFailed)?;
    for index in 0..count {
        directions.push(direction(
            points[index],
            points[(index + 1) % points.len()],
        )?);
    }
    for (index, &tangent) in directions.iter().enumerate() {
        let mut a = points[index];
        let mut b = points[(index + 1) % points.len()];
        if !closed && paint.state.line_cap == 2 {
            if index == 0 {
                a = sub(a, scale(tangent, radius));
            }
            if index + 1 == count {
                b = add(b, scale(tangent, radius));
            }
        }
        let n = normal(tangent, radius);
        emit(&[sub(a, n), sub(b, n), add(b, n), add(a, n)])?;
    }
    if !closed && paint.state.line_cap == 1 {
        round_disk(points[0], radius, device_scale, emit)?;
        round_disk(points[points.len() - 1], radius, device_scale, emit)?;
    }
    let miter_limit = (paint.state.line_join == 0).then_some(paint.state.miter_limit);
    for index in 0..count {
        if !closed && index == 0 {
            continue;
        }
        let previous = (index + count - 1) % count;
        if paint.state.line_join == 1 {
            round_disk(points[index], radius, device_scale, emit)?;
            continue;
        }
        join(
            points[index],
            directions[previous],
            directions[index],
            radius,
            miter_limit,
            emit,
        )?;
    }
    points.clear();
    Ok(())
}

/// Emits user-space outline components without approximating unsupported
/// line styles. The caller charges vertices and projects them before fill.
pub(crate) fn stroke_polygons(
    paint: &ClassicPathPaint,
    segments: &[PdfPathSegment],
    device_scale: f64,
    mut emit: impl FnMut(&[PdfPoint]) -> Result<(), RasterError>,
) -> Result<(), RasterError> {
    if paint.state.line_width <= 0.0
        || !matches!(paint.state.line_cap, 0..=2)
        || !matches!(paint.state.line_join, 0..=2)
    {
        return Err(RasterError::UnsupportedStroke);
    }
    let mut points = Vec::new();
    for segment in segments {
        match *segment {
            PdfPathSegment::Move(point) => {
                subpath(&mut points, false, paint, device_scale, &mut emit)?;
                points.push(point);
            }
            PdfPathSegment::Line(point) => {
                if points.is_empty() {
                    return Err(RasterError::InvalidPath);
                }
                if points.last() == Some(&point) {
                    return Err(RasterError::UnsupportedStroke);
                }
                points.push(point);
            }
            PdfPathSegment::Close => subpath(&mut points, true, paint, device_scale, &mut emit)?,
            PdfPathSegment::Cubic { .. } => return Err(RasterError::UnsupportedCurve),
        }
    }
    subpath(&mut points, false, paint, device_scale, &mut emit)
}

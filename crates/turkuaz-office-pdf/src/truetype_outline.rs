// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/truetype_outline.rs
// Amac: TrueType konturlarini mevcut PDF vektor yoluna donusturur
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Implied on-curve midpoints and exact quadratic degree elevation
// Bagimli Oldugu Katman: Service -> Model

use crate::model::{PdfPathSegment, PdfPoint};
use crate::truetype_glyph::{TrueTypeGlyphPoint, TrueTypeSimpleGlyph};

fn point(value: TrueTypeGlyphPoint) -> PdfPoint {
    PdfPoint {
        x: f64::from(value.x),
        y: f64::from(value.y),
    }
}

fn midpoint(a: PdfPoint, b: PdfPoint) -> PdfPoint {
    PdfPoint {
        x: f64::midpoint(a.x, b.x),
        y: f64::midpoint(a.y, b.y),
    }
}

fn control_from(endpoint: PdfPoint, control: PdfPoint) -> PdfPoint {
    PdfPoint {
        x: endpoint.x + (control.x - endpoint.x) * (2.0 / 3.0),
        y: endpoint.y + (control.y - endpoint.y) * (2.0 / 3.0),
    }
}

// @dev-id TO-PDF-TTF-OUTLINE-001
// Degree elevation preserves the quadratic curve, up to floating-point
// rounding. Reuse the existing cubic path representation and rasterizer.
fn quadratic(start: PdfPoint, control: PdfPoint, end: PdfPoint) -> PdfPathSegment {
    PdfPathSegment::Cubic {
        control1: control_from(start, control),
        control2: control_from(end, control),
        end,
    }
}

fn append_contour(points: &[TrueTypeGlyphPoint], segments: &mut Vec<PdfPathSegment>) {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return;
    };
    // Rotate the cyclic contour logically instead of copying points.
    // With no explicit on-curve endpoint at either end, their midpoint
    // is the implied starting point (including half design units).
    let (start, rest) = if first.on_curve {
        (point(first), &points[1..])
    } else if last.on_curve {
        (point(last), &points[..points.len() - 1])
    } else {
        (midpoint(point(last), point(first)), points)
    };
    segments.push(PdfPathSegment::Move(start));
    let mut current = start;
    let mut pending = None;
    for &value in rest {
        let next = point(value);
        if value.on_curve {
            if let Some(control) = pending.take() {
                segments.push(quadratic(current, control, next));
            } else {
                segments.push(PdfPathSegment::Line(next));
            }
            current = next;
        } else {
            if let Some(control) = pending.replace(next) {
                let implied = midpoint(control, next);
                segments.push(quadratic(current, control, implied));
                current = implied;
            }
        }
    }
    if let Some(control) = pending {
        segments.push(quadratic(current, control, start));
    }
    segments.push(PdfPathSegment::Close);
}

/// Build closed, unhinted cubic vector paths in the original font design
/// coordinate space. The validated simple glyph owns all contour indices.
/// Consecutive off-curve points introduce implied on-curve midpoints;
/// original winding and contour boundaries are retained. Empty glyphs
/// produce no segments. At most one segment per source point plus two
/// per contour is allocated, bounded by the simple glyph parser.
/// No normalization, scaling, fill, hinting or rasterization is performed.
#[must_use]
pub fn build_truetype_simple_outline(glyph: &TrueTypeSimpleGlyph) -> Vec<PdfPathSegment> {
    let points = glyph.points();
    let mut segments =
        Vec::with_capacity(points.len() + 2 * glyph.contour_ends().len());
    let mut start = 0;
    for &end in glyph.contour_ends() {
        let end = usize::from(end) + 1;
        append_contour(&points[start..end], &mut segments);
        start = end;
    }
    segments
}

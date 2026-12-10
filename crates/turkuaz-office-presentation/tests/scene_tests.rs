// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-presentation/tests/scene_tests.rs
// Amac: Presentation public scene API regresyonlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.2.0
// Aciklama: Identity, revision, geometry, stacking, deletion ve text budget
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_presentation::{Presentation, PresentationError, SceneRect, SlideSize};

fn presentation() -> Presentation {
    Presentation::new(SlideSize {
        width: 960_000,
        height: 540_000,
    })
    .unwrap()
}

fn rect() -> SceneRect {
    SceneRect {
        x: 10_000,
        y: 10_000,
        width: 100_000,
        height: 30_000,
    }
}

#[test]
fn slide_dimensions_must_be_positive_and_bounded() {
    for width in [0, u32::MAX] {
        assert_eq!(
            Presentation::new(SlideSize { width, height: 1 }),
            Err(PresentationError::InvalidSlideSize)
        );
    }
}

#[test]
fn creates_ordered_slides_and_unicode_text() {
    let mut doc = presentation();
    let first = doc.append_slide(0).unwrap();
    let second = doc.append_slide(1).unwrap();
    let element = doc
        .append_text(2, first, rect(), "Türkçe: İğüşöç".into())
        .unwrap();
    assert_eq!(doc.revision(), 3);
    assert_eq!(doc.slides()[0].id(), first);
    assert_eq!(doc.slides()[1].id(), second);
    assert_eq!(doc.slides()[0].elements()[0].id(), element);
    assert_eq!(doc.slides()[0].elements()[0].text(), "Türkçe: İğüşöç");
    assert_eq!(doc.slides()[0].elements()[0].rect(), rect());
}

#[test]
fn stale_revision_is_atomic() {
    let mut doc = presentation();
    let slide = doc.append_slide(0).unwrap();
    let before = doc.clone();
    assert_eq!(
        doc.append_text(0, slide, rect(), "stale".into()),
        Err(PresentationError::RevisionConflict)
    );
    assert_eq!(doc, before);
}

#[test]
fn out_of_bounds_and_overflow_geometry_are_atomic() {
    let mut doc = presentation();
    let slide = doc.append_slide(0).unwrap();
    let before = doc.clone();
    for x in [950_000, u32::MAX] {
        assert_eq!(
            doc.append_text(1, slide, SceneRect { x, ..rect() }, "bad".into()),
            Err(PresentationError::InvalidGeometry)
        );
        assert_eq!(doc, before);
    }
}

#[test]
fn move_preserves_identity_and_noop_revision() {
    let mut doc = presentation();
    let first = doc.append_slide(0).unwrap();
    let second = doc.append_slide(1).unwrap();
    assert!(doc.move_slide(2, first, 1).unwrap());
    assert_eq!(doc.slides()[0].id(), second);
    assert_eq!(doc.slides()[1].id(), first);
    assert!(!doc.move_slide(3, first, 1).unwrap());
    assert_eq!(doc.revision(), 3);
    let before = doc.clone();
    assert_eq!(
        doc.move_slide(3, first, 2),
        Err(PresentationError::InvalidSlideIndex)
    );
    assert_eq!(doc, before);
}

#[test]
fn removal_does_not_reuse_ids() {
    let mut doc = presentation();
    let first = doc.append_slide(0).unwrap();
    doc.remove_slide(1, first).unwrap();
    let next = doc.append_slide(2).unwrap();
    assert_ne!(first, next);
    let before = doc.clone();
    assert_eq!(
        doc.remove_slide(3, first),
        Err(PresentationError::SlideNotFound)
    );
    assert_eq!(doc, before);
}

#[test]
fn text_replacement_is_bounded_and_revision_aware() {
    let mut doc = presentation();
    let slide = doc.append_slide(0).unwrap();
    let element = doc.append_text(1, slide, rect(), "old".into()).unwrap();
    let before = doc.clone();
    assert_eq!(
        doc.set_text(2, slide, element, "x".repeat(65_537)),
        Err(PresentationError::TextLimit)
    );
    assert_eq!(doc, before);
    assert!(doc.set_text(2, slide, element, "new".into()).unwrap());
    assert!(!doc.set_text(3, slide, element, "new".into()).unwrap());
    assert_eq!(doc.revision(), 3);
    assert_eq!(doc.slides()[0].elements()[0].text(), "new");
}

#[test]
fn total_text_budget_is_bounded_and_reclaimed() {
    let mut doc = presentation();
    let slide = doc.append_slide(0).unwrap();
    for expected in 1..=256 {
        doc.append_text(expected, slide, rect(), "x".repeat(65_536))
            .unwrap();
    }
    assert_eq!(
        doc.append_text(257, slide, rect(), "x".into()),
        Err(PresentationError::TextLimit)
    );
    doc.remove_slide(257, slide).unwrap();
    let replacement = doc.append_slide(258).unwrap();
    assert!(
        doc.append_text(259, replacement, rect(), "x".into())
            .is_ok()
    );
}

#[test]
fn element_geometry_preserves_identity_and_content() {
    let mut doc = presentation();
    let slide = doc.append_slide(0).unwrap();
    let element = doc.append_text(1, slide, rect(), "text".into()).unwrap();
    let moved = SceneRect {
        x: 40_000,
        y: 50_000,
        width: 120_000,
        height: 60_000,
    };
    assert!(doc.set_element_rect(2, slide, element, moved).unwrap());
    let item = &doc.slides()[0].elements()[0];
    assert_eq!(item.id(), element);
    assert_eq!(item.text(), "text");
    assert_eq!(item.rect(), moved);
    assert!(!doc.set_element_rect(3, slide, element, moved).unwrap());
    assert_eq!(doc.revision(), 3);
}

#[test]
fn invalid_element_geometry_and_stale_revision_are_atomic() {
    let mut doc = presentation();
    let slide = doc.append_slide(0).unwrap();
    let element = doc.append_text(1, slide, rect(), "text".into()).unwrap();
    let before = doc.clone();
    for invalid in [
        SceneRect { width: 0, ..rect() },
        SceneRect {
            x: u32::MAX,
            ..rect()
        },
        SceneRect {
            y: 540_000,
            ..rect()
        },
    ] {
        assert_eq!(
            doc.set_element_rect(2, slide, element, invalid),
            Err(PresentationError::InvalidGeometry)
        );
        assert_eq!(doc, before);
    }
    assert_eq!(
        doc.set_element_rect(1, slide, element, rect()),
        Err(PresentationError::RevisionConflict)
    );
    assert_eq!(doc, before);
}

#[test]
fn stacking_order_changes_without_recreating_elements() {
    let mut doc = presentation();
    let slide = doc.append_slide(0).unwrap();
    let first = doc.append_text(1, slide, rect(), "first".into()).unwrap();
    let second = doc.append_text(2, slide, rect(), "second".into()).unwrap();
    let third = doc.append_text(3, slide, rect(), "third".into()).unwrap();
    assert!(doc.move_element(4, slide, first, 2).unwrap());
    let ids: Vec<_> = doc.slides()[0].elements().iter().map(|e| e.id()).collect();
    assert_eq!(ids, vec![second, third, first]);
    assert!(!doc.move_element(5, slide, first, 2).unwrap());
    let before = doc.clone();
    assert_eq!(
        doc.move_element(5, slide, second, 3),
        Err(PresentationError::InvalidElementIndex)
    );
    assert_eq!(
        doc.move_element(4, slide, third, 0),
        Err(PresentationError::RevisionConflict)
    );
    assert_eq!(doc, before);
}

#[test]
fn element_identity_cannot_be_used_on_another_slide() {
    let mut doc = presentation();
    let first = doc.append_slide(0).unwrap();
    let second = doc.append_slide(1).unwrap();
    let element = doc.append_text(2, first, rect(), "text".into()).unwrap();
    let before = doc.clone();
    assert_eq!(
        doc.set_element_rect(3, second, element, rect()),
        Err(PresentationError::ElementNotFound)
    );
    assert_eq!(
        doc.move_element(3, second, element, 0),
        Err(PresentationError::ElementNotFound)
    );
    assert_eq!(
        doc.remove_element(3, second, element),
        Err(PresentationError::ElementNotFound)
    );
    assert_eq!(doc, before);
}

#[test]
fn removed_element_releases_text_budget_and_never_reuses_identity() {
    let mut doc = presentation();
    let slide = doc.append_slide(0).unwrap();
    let first = doc
        .append_text(1, slide, rect(), "x".repeat(65_536))
        .unwrap();
    for expected in 2..=256 {
        doc.append_text(expected, slide, rect(), "x".repeat(65_536))
            .unwrap();
    }
    let before = doc.clone();
    assert_eq!(
        doc.remove_element(256, slide, first),
        Err(PresentationError::RevisionConflict)
    );
    assert_eq!(doc, before);
    doc.remove_element(257, slide, first).unwrap();
    assert_eq!(
        doc.remove_element(258, slide, first),
        Err(PresentationError::ElementNotFound)
    );
    let replacement = doc
        .append_text(258, slide, rect(), "y".repeat(65_536))
        .unwrap();
    assert_ne!(first, replacement);
    assert_eq!(doc.slides()[0].elements().len(), 256);
    assert_eq!(doc.revision(), 259);
}

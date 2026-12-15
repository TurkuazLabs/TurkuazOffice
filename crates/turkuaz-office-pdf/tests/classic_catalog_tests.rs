// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/classic_catalog_tests.rs
// Amac: Katalog, kok Pages ve exact reference kontratini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Root metadata, physical boundaries, policy ve negative fixtures
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{
    ClassicCatalog, ClassicCatalogError, ClassicPageLayout, ClassicPageTree, ClassicPageTreeError,
    ClassicTrailerError, DirectValueError, MAX_DICTIONARY_OBJECT_BYTES, MAX_PAGE_TREE_DEPTH,
    PageGeometryError, PdfEnvelope, PdfObjectReference, PdfRectangle, read_classic_catalog,
    read_classic_page_layout, read_classic_page_tree, read_pdf_envelope,
};

const CATALOG: &str = "<< /Type /Catalog /Pages 2 0 R >>\nendobj\n";
const PAGES: &str = "<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n";
const PAGE: &str = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>\nendobj\n";

fn envelope(objects: &[&str], extra: &str) -> PdfEnvelope {
    let mut body = String::from("%PDF-1.7\n");
    let size = objects.len() + 1;
    let mut records = format!("0 {size}\n0000000000 65535 f \n");
    for (index, object) in objects.iter().enumerate() {
        let offset = body.len();
        records.push_str(&format!("{offset:010} 00000 n \n"));
        body.push_str(&format!("{} 0 obj\n{object}", index + 1));
    }
    let bytes = format!(
        "{body}xref\n{records}trailer\n<< /Size {size} /Root 1 0 R {extra} >>\nstartxref\n{}\n%%EOF\n",
        body.len()
    );
    read_pdf_envelope(bytes.as_bytes()).unwrap()
}

fn inspect(objects: &[&str], extra: &str) -> Result<ClassicCatalog, ClassicCatalogError> {
    read_classic_catalog(&envelope(objects, extra))
}

fn inspect_tree(objects: &[&str]) -> Result<ClassicPageTree, ClassicPageTreeError> {
    read_classic_page_tree(&envelope(objects, ""))
}

fn reference(object_number: u32) -> PdfObjectReference {
    PdfObjectReference {
        object_number,
        generation: 0,
    }
}

#[test]
fn reads_catalog_and_root_pages_metadata() {
    let result = inspect(&[CATALOG, PAGES, PAGE], "").unwrap();
    assert_eq!(
        result,
        ClassicCatalog {
            catalog: reference(1),
            pages_root: reference(2),
            declared_page_count: 1,
            direct_children: vec![reference(3)],
        }
    );
}

#[test]
fn preserves_declared_count_without_claiming_traversal() {
    let pages = "<< /Type /Pages /Count 42 /Kids [3 0 R] >>\nendobj\n";
    let result = inspect(&[CATALOG, pages, PAGE], "").unwrap();
    assert_eq!(result.declared_page_count, 42);
    assert_eq!(result.direct_children.len(), 1);
}

#[test]
fn rejects_wrong_catalog_type_or_missing_pages_reference() {
    for catalog in [
        "<< /Type /Page /Pages 2 0 R >>\nendobj\n",
        "<< /Type /Catalog >>\nendobj\n",
        "<< /Type /Catalog /Pages 2 >>\nendobj\n",
    ] {
        assert_eq!(
            inspect(&[catalog, PAGES, PAGE], ""),
            Err(ClassicCatalogError::InvalidCatalog)
        );
    }
}

#[test]
fn rejects_invalid_root_reference_and_type() {
    let catalog = "<< /Type /Catalog /Pages 2 1 R >>\nendobj\n";
    assert_eq!(
        inspect(&[catalog, PAGES, PAGE], ""),
        Err(ClassicCatalogError::InvalidReference(PdfObjectReference {
            object_number: 2,
            generation: 1,
        }))
    );
    let catalog = "<< /Type /Catalog /Pages 1 0 R >>\nendobj\n";
    assert_eq!(
        inspect(&[catalog, PAGES, PAGE], ""),
        Err(ClassicCatalogError::InvalidPagesRoot)
    );
    assert_eq!(
        inspect(&[CATALOG, PAGE], ""),
        Err(ClassicCatalogError::InvalidPagesRoot)
    );
    let pages = "<< /Type /Pages /Parent 1 0 R /Count 0 /Kids [] >>\nendobj\n";
    assert_eq!(
        inspect(&[CATALOG, pages], ""),
        Err(ClassicCatalogError::InvalidPagesRoot)
    );
}

#[test]
fn rejects_invalid_counts_and_direct_child_lists() {
    for count in ["-1", "100001", "null"] {
        let pages = format!("<< /Type /Pages /Count {count} /Kids [] >>\nendobj\n");
        assert_eq!(
            inspect(&[CATALOG, &pages], ""),
            Err(ClassicCatalogError::InvalidCount)
        );
    }
    for kids in ["null", "[3]", "[2 0 R]", "[1 0 R]", "[3 0 R 3 0 R]"] {
        let pages = format!("<< /Type /Pages /Count 1 /Kids {kids} >>\nendobj\n");
        assert_eq!(
            inspect(&[CATALOG, &pages, PAGE], ""),
            Err(ClassicCatalogError::InvalidChildren)
        );
    }
    let pages = "<< /Type /Pages /Count 1 /Kids [9 0 R] >>\nendobj\n";
    assert_eq!(
        inspect(&[CATALOG, pages, PAGE], ""),
        Err(ClassicCatalogError::InvalidReference(reference(9)))
    );
}

#[test]
fn requires_complete_non_stream_dictionary_and_endobj() {
    for catalog in [
        "<< /Type /Catalog /Pages 2 0 R >>\n",
        "<< /Type /Catalog /Pages 2 0 R >>\nendobject\n",
        "<< /Type /Catalog /Pages 2 0 R >>\nstream\nendstream\nendobj\n",
    ] {
        assert_eq!(
            inspect(&[catalog, PAGES, PAGE], ""),
            Err(ClassicCatalogError::Dictionary(
                reference(1),
                DirectValueError::InvalidSyntax
            ))
        );
    }
    let catalog = "<< /Type /Catalog /Pages 2 0 R >>\nendobj\nextra\n";
    assert_eq!(
        inspect(&[catalog, PAGES, PAGE], ""),
        Err(ClassicCatalogError::Dictionary(
            reference(1),
            DirectValueError::TrailingData
        ))
    );
}

#[test]
fn enforces_object_span_budget() {
    let catalog = format!(
        "<< /Type /Catalog /Pages 2 0 R /Extra /{} >>\nendobj\n",
        "A".repeat(MAX_DICTIONARY_OBJECT_BYTES)
    );
    assert_eq!(
        inspect(&[&catalog, PAGES, PAGE], ""),
        Err(ClassicCatalogError::ObjectByteLimit(reference(1)))
    );
}

#[test]
fn rejects_encrypted_trailer_before_resolving_catalog() {
    assert_eq!(
        inspect(&[CATALOG, PAGES, PAGE], "/Encrypt 1 0 R"),
        Err(ClassicCatalogError::Trailer(ClassicTrailerError::Encrypted))
    );
}

#[test]
fn traverses_nested_pages_in_kids_order() {
    let root = "<< /Type /Pages /Count 3 /Kids [4 0 R 3 0 R] >>\nendobj\n";
    let branch = "<< /Type /Pages /Parent 2 0 R /Count 2 /Kids [6 0 R 5 0 R] >>\nendobj\n";
    let child = "<< /Type /Page /Parent 4 0 R >>\nendobj\n";
    let result = inspect_tree(&[CATALOG, root, PAGE, branch, child, child]).unwrap();
    assert_eq!(result.page_count, 3);
    assert_eq!(result.pages, vec![reference(6), reference(5), reference(3)]);
    assert_eq!(result.pages_root, reference(2));
    assert_eq!(result.catalog, reference(1));
}

#[test]
fn verifies_empty_root() {
    let root = "<< /Type /Pages /Count 0 /Kids [] >>\nendobj\n";
    let result = inspect_tree(&[CATALOG, root]).unwrap();
    assert_eq!(result.page_count, 0);
    assert!(result.pages.is_empty());
}

#[test]
fn rejects_incorrect_root_and_nested_counts() {
    let root = "<< /Type /Pages /Count 42 /Kids [3 0 R] >>\nendobj\n";
    assert_eq!(
        inspect_tree(&[CATALOG, root, PAGE]),
        Err(ClassicPageTreeError::CountMismatch {
            node: reference(2),
            declared: 42,
            actual: 1,
        })
    );
    let root = "<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n";
    let branch = "<< /Type /Pages /Parent 2 0 R /Count 2 /Kids [4 0 R] >>\nendobj\n";
    let leaf = "<< /Type /Page /Parent 3 0 R >>\nendobj\n";
    assert_eq!(
        inspect_tree(&[CATALOG, root, branch, leaf]),
        Err(ClassicPageTreeError::CountMismatch {
            node: reference(3),
            declared: 2,
            actual: 1,
        })
    );
}

#[test]
fn rejects_cycles_and_shared_descendants() {
    let cycle = "<< /Type /Pages /Parent 2 0 R /Count 1 /Kids [2 0 R] >>\nendobj\n";
    assert_eq!(
        inspect_tree(&[CATALOG, PAGES, cycle]),
        Err(ClassicPageTreeError::RepeatedNode(reference(2)))
    );
    let root = "<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>\nendobj\n";
    let left = "<< /Type /Pages /Parent 2 0 R /Count 1 /Kids [5 0 R] >>\nendobj\n";
    let right = left;
    let leaf = "<< /Type /Page /Parent 3 0 R >>\nendobj\n";
    assert_eq!(
        inspect_tree(&[CATALOG, root, left, right, leaf]),
        Err(ClassicPageTreeError::RepeatedNode(reference(5)))
    );
}

#[test]
fn requires_exact_parent_identity_and_type() {
    for leaf in [
        "<< /Type /Page >>\nendobj\n",
        "<< /Type /Page /Parent 1 0 R >>\nendobj\n",
        "<< /Type /Page /Parent 2 1 R >>\nendobj\n",
    ] {
        assert_eq!(
            inspect_tree(&[CATALOG, PAGES, leaf]),
            Err(ClassicPageTreeError::InvalidParent(reference(3)))
        );
    }
    let leaf = "<< /Type /Catalog /Parent 2 0 R >>\nendobj\n";
    assert_eq!(
        inspect_tree(&[CATALOG, PAGES, leaf]),
        Err(ClassicPageTreeError::InvalidType(reference(3)))
    );
}

#[test]
fn rejects_malformed_nested_children_and_counts() {
    let branch = "<< /Type /Pages /Parent 2 0 R /Count -1 /Kids [] >>\nendobj\n";
    assert_eq!(
        inspect_tree(&[CATALOG, PAGES, branch]),
        Err(ClassicPageTreeError::InvalidCount(reference(3)))
    );
    let branch = "<< /Type /Pages /Parent 2 0 R /Count 1 /Kids [4] >>\nendobj\n";
    assert_eq!(
        inspect_tree(&[CATALOG, PAGES, branch]),
        Err(ClassicPageTreeError::InvalidChildren(reference(3)))
    );
    let leaf = "<< /Type /Page /Parent 2 0 R /Kids [] >>\nendobj\n";
    assert_eq!(
        inspect_tree(&[CATALOG, PAGES, leaf]),
        Err(ClassicPageTreeError::InvalidChildren(reference(3)))
    );
}

#[test]
fn rejects_dangling_or_wrong_generation_nested_reference() {
    for reference_text in ["9 0 R", "4 1 R"] {
        let branch =
            format!("<< /Type /Pages /Parent 2 0 R /Count 1 /Kids [{reference_text}] >>\nendobj\n");
        let leaf = "<< /Type /Page /Parent 3 0 R >>\nendobj\n";
        assert!(matches!(
            inspect_tree(&[CATALOG, PAGES, &branch, leaf]),
            Err(ClassicPageTreeError::Catalog(
                ClassicCatalogError::InvalidReference(_)
            ))
        ));
    }
}

#[test]
fn rejects_excessive_tree_depth() {
    let mut objects = vec![CATALOG.to_owned(), PAGES.to_owned()];
    for depth in 1..=MAX_PAGE_TREE_DEPTH {
        let parent = depth + 1;
        let child = depth + 3;
        objects.push(format!(
            "<< /Type /Pages /Parent {parent} 0 R /Count 1 /Kids [{child} 0 R] >>\nendobj\n"
        ));
    }
    objects.push(format!(
        "<< /Type /Page /Parent {} 0 R >>\nendobj\n",
        MAX_PAGE_TREE_DEPTH + 2
    ));
    let refs: Vec<_> = objects.iter().map(String::as_str).collect();
    assert_eq!(
        inspect_tree(&refs),
        Err(ClassicPageTreeError::DepthLimit(reference(
            u32::try_from(MAX_PAGE_TREE_DEPTH + 3).unwrap()
        )))
    );
}

fn inspect_layout(objects: &[&str]) -> Result<ClassicPageLayout, ClassicPageTreeError> {
    read_classic_page_layout(&envelope(objects, ""))
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

#[test]
fn resolves_default_geometry_in_points() {
    let layout = inspect_layout(&[CATALOG, PAGES, PAGE]).unwrap();
    assert_eq!(layout.tree.page_count, 1);
    assert_eq!(layout.pages.len(), 1);
    let page = &layout.pages[0];
    assert_eq!(page.page, reference(3));
    assert_eq!(page.rotation_degrees, 0);
    assert_eq!(page.media_box, page.crop_box);
    near(page.width_points, 612.0);
    near(page.height_points, 792.0);
    near(page.user_unit, 1.0);
}

#[test]
fn inherits_geometry_and_keeps_sibling_overrides_local() {
    let root = "<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] /MediaBox [0 0 600 800] /Rotate 90 >>\nendobj\n";
    let a = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] /Rotate 0 >>\nendobj\n";
    let b = "<< /Type /Page /Parent 2 0 R /MediaBox null >>\nendobj\n";
    let layout = inspect_layout(&[CATALOG, root, a, b]).unwrap();
    near(layout.pages[0].width_points, 100.0);
    near(layout.pages[0].height_points, 200.0);
    near(layout.pages[1].width_points, 800.0);
    near(layout.pages[1].height_points, 600.0);
    assert_eq!(layout.pages[1].rotation_degrees, 90);
}

#[test]
fn resolves_nested_crop_decimal_rotation_and_scale() {
    let root =
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [100.5 200.5 -.5 -.5] >>\nendobj\n";
    let branch = "<< /Type /Pages /Parent 2 0 R /Count 1 /Kids [4 0 R] /CropBox [-10 10 90.5 210] /Rotate -90 >>\nendobj\n";
    let leaf = "<< /Type /Page /Parent 3 0 R /UserUnit 2.5 >>\nendobj\n";
    let layout = inspect_layout(&[CATALOG, root, branch, leaf]).unwrap();
    let page = &layout.pages[0];
    assert_eq!(page.rotation_degrees, 270);
    assert_eq!(
        page.crop_box,
        PdfRectangle {
            left: -0.5,
            bottom: 10.0,
            right: 90.5,
            top: 200.5,
        }
    );
    near(page.width_points, 476.25);
    near(page.height_points, 227.5);
}

#[test]
fn rejects_missing_or_invalid_media_box() {
    let missing = "<< /Type /Page /Parent 2 0 R >>\nendobj\n";
    assert_eq!(
        inspect_layout(&[CATALOG, PAGES, missing]),
        Err(ClassicPageTreeError::Geometry(
            PageGeometryError::MissingMediaBox(reference(3))
        ))
    );
    for box_value in [
        "[0 0 0 100]",
        "[0 0 100]",
        "[0 0 /X 100]",
        "4 0 R",
        "[0 0 1000000001 100]",
    ] {
        let leaf = format!("<< /Type /Page /Parent 2 0 R /MediaBox {box_value} >>\nendobj\n");
        assert_eq!(
            inspect_layout(&[CATALOG, PAGES, &leaf]),
            Err(ClassicPageTreeError::Geometry(
                PageGeometryError::InvalidMediaBox(reference(3))
            ))
        );
    }
}

#[test]
fn rejects_invalid_or_disjoint_crop_box() {
    let bad =
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /CropBox [0 0 0 1] >>\nendobj\n";
    let disjoint = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /CropBox [200 200 300 300] >>\nendobj\n";
    assert_eq!(
        inspect_layout(&[CATALOG, PAGES, bad]),
        Err(ClassicPageTreeError::Geometry(
            PageGeometryError::InvalidCropBox(reference(3))
        ))
    );
    assert_eq!(
        inspect_layout(&[CATALOG, PAGES, disjoint]),
        Err(ClassicPageTreeError::Geometry(
            PageGeometryError::EmptyVisibleBox(reference(3))
        ))
    );
}

#[test]
fn rejects_invalid_rotation_and_user_unit() {
    for value in ["45", "90.0", "/Bad"] {
        let leaf = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Rotate {value} >>\nendobj\n"
        );
        assert_eq!(
            inspect_layout(&[CATALOG, PAGES, &leaf]),
            Err(ClassicPageTreeError::Geometry(
                PageGeometryError::InvalidRotation(reference(3))
            ))
        );
    }
    for value in ["0", "-1", "75001", "/Bad", "4 0 R"] {
        let leaf = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /UserUnit {value} >>\nendobj\n"
        );
        assert_eq!(
            inspect_layout(&[CATALOG, PAGES, &leaf]),
            Err(ClassicPageTreeError::Geometry(
                PageGeometryError::InvalidUserUnit(reference(3))
            ))
        );
    }
}

#[test]
fn normalizes_rotation_without_inheriting_user_unit() {
    let root = "<< /Type /Pages /Count 1 /Kids [3 0 R] /Rotate 450 /UserUnit 2 >>\nendobj\n";
    let layout = inspect_layout(&[CATALOG, root, PAGE]).unwrap();
    assert_eq!(layout.pages[0].rotation_degrees, 90);
    near(layout.pages[0].user_unit, 1.0);
    near(layout.pages[0].width_points, 792.0);
}

#[test]
fn tree_only_api_does_not_require_geometry_but_layout_requires_counts() {
    let leaf = "<< /Type /Page /Parent 2 0 R >>\nendobj\n";
    assert_eq!(inspect_tree(&[CATALOG, PAGES, leaf]).unwrap().page_count, 1);
    let root = "<< /Type /Pages /Count 2 /Kids [3 0 R] >>\nendobj\n";
    assert_eq!(
        inspect_layout(&[CATALOG, root, PAGE]),
        Err(ClassicPageTreeError::CountMismatch {
            node: reference(2),
            declared: 2,
            actual: 1,
        })
    );
}

fn viewport_point(x: f64, y: f64) -> turkuaz_office_pdf::PdfPoint {
    turkuaz_office_pdf::PdfPoint { x, y }
}

#[test]
fn viewport_maps_all_rotations_and_crop_origins() {
    use turkuaz_office_pdf::read_classic_page_viewport;

    for (rotation, dimensions, expected) in [
        (0, (100, 200), (20.0, 170.0)),
        (90, (200, 100), (30.0, 20.0)),
        (180, (100, 200), (80.0, 30.0)),
        (270, (200, 100), (170.0, 80.0)),
    ] {
        let leaf = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [-10 -20 90 180] /Rotate {rotation} >>\nendobj\n"
        );
        let pdf = envelope(&[CATALOG, PAGES, &leaf], "");
        let viewport = read_classic_page_viewport(&pdf, 0, 72.0, 1.0).unwrap();
        assert_eq!(viewport.page(), reference(3));
        assert_eq!(viewport.pixel_dimensions(), dimensions);
        let point = viewport_point(10.0, 10.0);
        let mapped = viewport.project(point).unwrap();
        assert_eq!(mapped, viewport_point(expected.0, expected.1));
        assert_eq!(viewport.unproject(mapped).unwrap(), point);
    }
}

#[test]
fn viewport_applies_dpi_zoom_user_unit_and_ceil() {
    use turkuaz_office_pdf::read_classic_page_viewport;

    let leaf = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10.5 20.25] /UserUnit 2 >>\nendobj\n";
    let pdf = envelope(&[CATALOG, PAGES, leaf], "");
    let viewport = read_classic_page_viewport(&pdf, 0, 144.0, 1.25).unwrap();
    assert_eq!(viewport.pixel_dimensions(), (53, 102));
    assert_eq!(
        viewport.project(viewport_point(10.5, 0.0)).unwrap(),
        viewport_point(52.5, 101.25)
    );
}

#[test]
fn viewport_uses_inherited_visible_crop_not_media_extent() {
    use turkuaz_office_pdf::read_classic_page_viewport;

    let root = "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 100 100] /CropBox [-20 10 80 120] /Rotate 90 >>\nendobj\n";
    let leaf = "<< /Type /Page /Parent 2 0 R >>\nendobj\n";
    let pdf = envelope(&[CATALOG, root, leaf], "");
    let viewport = read_classic_page_viewport(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(viewport.pixel_dimensions(), (90, 80));
    assert_eq!(
        viewport.project(viewport_point(0.0, 10.0)).unwrap(),
        viewport_point(0.0, 0.0)
    );
}

#[test]
fn viewport_projects_paint_matrix_before_page_rotation() {
    use turkuaz_office_pdf::{PdfAffineMatrix, read_classic_page_viewport};

    let leaf = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] /Rotate 90 >>\nendobj\n";
    let pdf = envelope(&[CATALOG, PAGES, leaf], "");
    let viewport = read_classic_page_viewport(&pdf, 0, 72.0, 1.0).unwrap();
    let matrix = PdfAffineMatrix([2.0, 0.0, 0.0, 3.0, 4.0, 5.0]);
    assert_eq!(
        viewport
            .project_user_point(matrix, viewport_point(2.0, 3.0))
            .unwrap(),
        viewport_point(14.0, 8.0)
    );
}

#[test]
fn viewport_rejects_invalid_settings_and_excessive_dimensions() {
    use turkuaz_office_pdf::{ClassicViewportError, ViewportError, read_classic_page_viewport};

    let pdf = envelope(&[CATALOG, PAGES, PAGE], "");
    for (dpi, zoom, expected) in [
        (f64::NAN, 1.0, ViewportError::InvalidDpi),
        (0.0, 1.0, ViewportError::InvalidDpi),
        (72.0, f64::INFINITY, ViewportError::InvalidZoom),
        (72.0, -1.0, ViewportError::InvalidZoom),
        (1200.0, 64.0, ViewportError::DimensionLimit),
        (72.0, 16.0, ViewportError::PixelLimit),
    ] {
        assert_eq!(
            read_classic_page_viewport(&pdf, 0, dpi, zoom),
            Err(ClassicViewportError::Viewport(expected))
        );
    }
    assert_eq!(
        read_classic_page_viewport(&pdf, 1, 72.0, 1.0),
        Err(ClassicViewportError::PageOutOfRange)
    );
}

#[test]
fn viewport_rejects_unbounded_coordinates_and_preserves_off_page_points() {
    use turkuaz_office_pdf::{PdfAffineMatrix, ViewportError, read_classic_page_viewport};

    let pdf = envelope(&[CATALOG, PAGES, PAGE], "");
    let viewport = read_classic_page_viewport(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(
        viewport.project(viewport_point(-5.0, 800.0)).unwrap(),
        viewport_point(-5.0, -8.0)
    );
    assert_eq!(
        viewport.project(viewport_point(f64::NAN, 0.0)),
        Err(ViewportError::CoordinateLimit)
    );
    assert_eq!(
        viewport.unproject(viewport_point(1.0e13, 0.0)),
        Err(ViewportError::CoordinateLimit)
    );
    let matrix = PdfAffineMatrix([1.0e9, 0.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(
        viewport.project_user_point(matrix, viewport_point(2.0, 0.0)),
        Err(ViewportError::CoordinateLimit)
    );
}

#[test]
fn page_fonts_resolve_inherited_indirect_resources_and_font_map() {
    use turkuaz_office_pdf::read_classic_page_fonts;

    let pages = "<< /Type /Pages /Count 1 /Kids [3 0 R] /Resources 4 0 R >>\nendobj\n";
    let resources = "<< /Font 5 0 R >>\nendobj\n";
    let bindings = "<< /F#31 6 0 R >>\nendobj\n";
    let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n";
    let pdf = envelope(&[CATALOG, pages, PAGE, resources, bindings, font], "");
    let result = read_classic_page_fonts(&pdf, 0).unwrap();
    assert_eq!(result.page, reference(3));
    assert_eq!(result.resource_owner, Some(reference(2)));
    assert_eq!(result.fonts.len(), 1);
    let font = &result.fonts[0];
    assert_eq!(font.name, b"F1");
    assert_eq!(font.reference, Some(reference(6)));
    assert_eq!(font.subtype, b"Type1");
    assert_eq!(font.base_font.as_deref(), Some(b"Helvetica".as_slice()));
}

#[test]
fn page_fonts_local_dictionary_shadows_ancestor_without_merging() {
    use turkuaz_office_pdf::read_classic_page_fonts;

    let pages = "<< /Type /Pages /Count 1 /Kids [3 0 R] /Resources << /Font << /Old 99 0 R >> >> >>\nendobj\n";
    let page = "<< /Type /Page /Parent 2 0 R /Resources << /Font << /Local << /Subtype /TrueType /BaseFont /Example >> >> >> >>\nendobj\n";
    let pdf = envelope(&[CATALOG, pages, page], "");
    let result = read_classic_page_fonts(&pdf, 0).unwrap();
    assert_eq!(result.resource_owner, Some(reference(3)));
    assert_eq!(result.fonts.len(), 1);
    assert_eq!(result.fonts[0].name, b"Local");
    assert_eq!(result.fonts[0].reference, None);
}

#[test]
fn page_fonts_distinguish_absent_null_and_empty_resources() {
    use turkuaz_office_pdf::read_classic_page_fonts;

    let pages = "<< /Type /Pages /Count 1 /Kids [3 0 R] /Resources << /Font << /F << /Subtype /Type3 >> >> >> >>\nendobj\n";
    for (resources, count, owner) in [
        ("", 1, Some(reference(2))),
        ("/Resources null", 1, Some(reference(2))),
        ("/Resources << >>", 0, Some(reference(3))),
    ] {
        let page = format!("<< /Type /Page /Parent 2 0 R {resources} >>\nendobj\n");
        let pdf = envelope(&[CATALOG, pages, &page], "");
        let result = read_classic_page_fonts(&pdf, 0).unwrap();
        assert_eq!(result.fonts.len(), count);
        assert_eq!(result.resource_owner, owner);
    }
    let pdf = envelope(&[CATALOG, PAGES, PAGE], "");
    let result = read_classic_page_fonts(&pdf, 0).unwrap();
    assert!(result.fonts.is_empty());
    assert_eq!(result.resource_owner, None);
}

#[test]
fn page_fonts_reject_invalid_resource_and_font_shapes() {
    use turkuaz_office_pdf::{FontResourceError, read_classic_page_fonts};

    for (resources, error) in [
        ("42", FontResourceError::InvalidResources),
        ("<< /Font [] >>", FontResourceError::InvalidFontMap),
        ("<< /Font << /F 42 >> >>", FontResourceError::InvalidFont),
        (
            "<< /Font << /F << /Subtype 4 >> >> >>",
            FontResourceError::InvalidFont,
        ),
        (
            "<< /Font << /F << /Type /Page /Subtype /Type1 >> >> >>",
            FontResourceError::InvalidFont,
        ),
    ] {
        let page = format!("<< /Type /Page /Parent 2 0 R /Resources {resources} >>\nendobj\n");
        let pdf = envelope(&[CATALOG, PAGES, &page], "");
        assert_eq!(read_classic_page_fonts(&pdf, 0), Err(error));
    }
}

#[test]
fn page_fonts_reject_wrong_generation_and_out_of_range_page() {
    use turkuaz_office_pdf::{FontResourceError, read_classic_page_fonts};

    let page = "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F 4 1 R >> >> >>\nendobj\n";
    let font = "<< /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n";
    let pdf = envelope(&[CATALOG, PAGES, page, font], "");
    assert_eq!(
        read_classic_page_fonts(&pdf, 0),
        Err(FontResourceError::Object(
            ClassicCatalogError::InvalidReference(PdfObjectReference {
                object_number: 4,
                generation: 1
            })
        ))
    );
    assert_eq!(
        read_classic_page_fonts(&pdf, 1),
        Err(FontResourceError::PageOutOfRange)
    );
}

#[test]
fn page_fonts_enforce_binding_limit_before_resolving_references() {
    use std::fmt::Write;
    use turkuaz_office_pdf::{FontResourceError, MAX_PAGE_FONT_RESOURCES, read_classic_page_fonts};

    let mut entries = String::new();
    for number in 0..=MAX_PAGE_FONT_RESOURCES {
        write!(entries, "/F{number} 99 0 R ").unwrap();
    }
    let page =
        format!("<< /Type /Page /Parent 2 0 R /Resources << /Font << {entries} >> >> >>\nendobj\n");
    let pdf = envelope(&[CATALOG, PAGES, &page], "");
    assert_eq!(
        read_classic_page_fonts(&pdf, 0),
        Err(FontResourceError::FontLimit)
    );
}

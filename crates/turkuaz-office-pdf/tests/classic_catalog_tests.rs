// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/classic_catalog_tests.rs
// Amac: Katalog, kok Pages ve exact reference kontratini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Root metadata, physical boundaries, policy ve negative fixtures
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{
    ClassicCatalog, ClassicCatalogError, ClassicPageTree, ClassicPageTreeError, ClassicTrailerError, DirectValueError,
    MAX_DICTIONARY_OBJECT_BYTES, MAX_PAGE_TREE_DEPTH, PdfEnvelope, PdfObjectReference, read_classic_catalog, read_classic_page_tree, read_pdf_envelope,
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
        let branch = format!(
            "<< /Type /Pages /Parent 2 0 R /Count 1 /Kids [{reference_text}] >>\nendobj\n"
        );
        let leaf = "<< /Type /Page /Parent 3 0 R >>\nendobj\n";
        assert!(matches!(
            inspect_tree(&[CATALOG, PAGES, &branch, leaf]),
            Err(ClassicPageTreeError::Catalog(ClassicCatalogError::InvalidReference(_)))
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

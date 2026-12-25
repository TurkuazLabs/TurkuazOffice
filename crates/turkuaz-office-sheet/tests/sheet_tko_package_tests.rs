// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/tests/sheet_tko_package_tests.rs
// Amac: Sheet native TKO v1 round-trip ve fail-closed testleri
// Modul - Test Rust
// Version: 0.1.0
// Aciklama: Canonical workbook, typed data, formula ve metadata kayipsizligi
// Bagimli Oldugu Katman: Service -> Tool

use std::collections::BTreeMap;

use turkuaz_office_core::config::constants::TKO_MANIFEST_ENTRY;
use turkuaz_office_core::tools::tko_archive_tool::TkoArchiveTool;
use turkuaz_office_core::{DocumentId, DocumentSchemaVersion};
use turkuaz_office_sheet::config::constants::{MAX_SHEET_ROWS, TKO_SHEET_CONTENT_ENTRY};
use turkuaz_office_sheet::{
    CellAddress, CellFormat, CellValue, ChartId, ChartType, ConditionalFormatRuleId, FormulaCell,
    HorizontalAlignment, InMemorySheetDocumentRepository, SequentialSheetIdTool, SheetChart,
    SheetConditionalFormatCondition, SheetConditionalFormatRule, SheetConditionalFormatStyle,
    SheetDocument, SheetError, SheetRange, SheetService, SheetTable, SheetTkoPackageError,
    SheetTkoPackageService, TableId, Worksheet, WorksheetId,
};

fn workbook() -> SheetDocument {
    let id = WorksheetId::new("worksheet-1");
    let range = SheetRange {
        start_row: 0,
        end_row: 2,
        start_column: 0,
        end_column: 1,
    };
    let a = CellAddress { row: 0, column: 0 };
    let table = SheetTable {
        id: TableId::new("table-1"),
        worksheet_id: id.clone(),
        name: "Table1".to_owned(),
        range,
    };
    let rule = SheetConditionalFormatRule {
        id: ConditionalFormatRuleId::new("conditional-format-1"),
        worksheet_id: id.clone(),
        range,
        condition: SheetConditionalFormatCondition::NumberGreaterThan(2.0),
        style: SheetConditionalFormatStyle::Success,
        priority: 1,
    };
    let chart = SheetChart {
        id: ChartId::new("chart-1"),
        worksheet_id: id.clone(),
        chart_type: ChartType::Bar,
        title: "Grafik".to_owned(),
        start_row: 0,
        end_row: 2,
        category_column: 0,
        value_column: 1,
    };
    SheetDocument {
        id: DocumentId::new("sheet-document-1"),
        title: "Bütçe 😀".to_owned(),
        schema_version: DocumentSchemaVersion::current(),
        revision: 42,
        worksheets: vec![
            Worksheet {
                id: id.clone(),
                name: "Satış".to_owned(),
                cells: BTreeMap::from([
                    (a, CellValue::Text("001 Türkçe".to_owned())),
                    (CellAddress { row: 0, column: 1 }, CellValue::Number(-12.75)),
                    (CellAddress { row: 1, column: 0 }, CellValue::Boolean(true)),
                    (
                        CellAddress { row: 1, column: 1 },
                        CellValue::Formula(FormulaCell {
                            expression: "=SUM(B1:B1)".to_owned(),
                        }),
                    ),
                ]),
            },
            Worksheet {
                id: WorksheetId::new("worksheet-2"),
                name: "Empty".to_owned(),
                cells: BTreeMap::new(),
            },
        ],
        cell_formats: BTreeMap::from([
            (
                id,
                BTreeMap::from([(
                    a,
                    CellFormat {
                        bold: true,
                        italic: true,
                        underline: true,
                        horizontal_alignment: HorizontalAlignment::Right,
                        decimal_places: Some(2),
                    },
                )]),
            ),
            (WorksheetId::new("worksheet-2"), BTreeMap::new()),
        ]),
        conditional_formats: BTreeMap::from([(rule.id.clone(), rule)]),
        tables: BTreeMap::from([(table.id.clone(), table)]),
        charts: BTreeMap::from([(chart.id.clone(), chart)]),
    }
}

#[test]
fn sheet_tko_round_trip_preserves_complete_canonical_workbook() {
    let document = workbook();
    let bytes = SheetTkoPackageService::serialize(&document, "0.3.1").expect("serialize");
    let restored = SheetTkoPackageService::deserialize(&bytes).expect("restore");
    assert_eq!(restored, document);
    let entries = TkoArchiveTool::decode(&bytes).expect("archive");
    assert_eq!(entries.len(), 2);
    assert!(entries.contains_key(TKO_MANIFEST_ENTRY));
    assert!(entries.contains_key(TKO_SHEET_CONTENT_ENTRY));
}

#[test]
fn sheet_tko_rejects_invalid_domain_values_before_serialization() {
    let mut doc = workbook();
    doc.worksheets[0].cells.insert(
        CellAddress {
            row: MAX_SHEET_ROWS,
            column: 0,
        },
        CellValue::Boolean(true),
    );
    assert_eq!(
        SheetTkoPackageService::serialize(&doc, "0.3.1"),
        Err(SheetTkoPackageError::Domain(SheetError::CellOutOfBounds))
    );
    let mut doc = workbook();
    doc.worksheets[0].cells.insert(
        CellAddress { row: 0, column: 0 },
        CellValue::Number(f64::NAN),
    );
    assert_eq!(
        SheetTkoPackageService::serialize(&doc, "0.3.1"),
        Err(SheetTkoPackageError::Domain(
            SheetError::CellNumberNotFinite
        ))
    );
}

#[test]
fn sheet_tko_rejects_duplicate_worksheet_and_orphan_metadata() {
    let mut doc = workbook();
    doc.worksheets.push(doc.worksheets[0].clone());
    assert_eq!(
        SheetTkoPackageService::serialize(&doc, "0.3.1"),
        Err(SheetTkoPackageError::DuplicateRecord)
    );
    let mut doc = workbook();
    doc.worksheets.pop();
    assert_eq!(
        SheetTkoPackageService::serialize(&doc, "0.3.1"),
        Err(SheetTkoPackageError::InvalidReference)
    );
}

fn fixture(manifest: &str, content: &str) -> Vec<u8> {
    TkoArchiveTool::encode(&[
        (TKO_MANIFEST_ENTRY, manifest.as_bytes()),
        (TKO_SHEET_CONTENT_ENTRY, content.as_bytes()),
    ])
    .expect("fixture archive")
}

const MANIFEST: &str = "format_version: 1\nschema_version: 1\ndocument_kind: sheet\ndocument_id: test\nrevision: 0\ncreated_by_app_version: '0.3.1'\nrequired_capabilities: []\n";
const CONTENT: &str = "id: test\ntitle: Test\nschema_version: 1\nrevision: 0\nworksheets:\n  - id: ws\n    name: Sheet1\n    cells: []\ncell_formats: []\nconditional_formats: []\ntables: []\ncharts: []\n";

#[test]
fn sheet_tko_rejects_incompatible_manifest() {
    assert!(SheetTkoPackageService::deserialize(&fixture(MANIFEST, CONTENT)).is_ok());
    for (old, new, expected) in [
        (
            "document_kind: sheet",
            "document_kind: writer",
            SheetTkoPackageError::InvalidDocumentKind,
        ),
        (
            "format_version: 1",
            "format_version: 2",
            SheetTkoPackageError::UnsupportedFormatVersion,
        ),
        (
            "schema_version: 1",
            "schema_version: 2",
            SheetTkoPackageError::FutureSchema,
        ),
        (
            "schema_version: 1",
            "schema_version: 0",
            SheetTkoPackageError::MigrationRequired,
        ),
        (
            "required_capabilities: []",
            "required_capabilities: [unknown]",
            SheetTkoPackageError::UnsupportedCapability,
        ),
        (
            "revision: 0",
            "revision: 1",
            SheetTkoPackageError::ManifestContentMismatch,
        ),
    ] {
        let manifest = MANIFEST.replace(old, new);
        assert_eq!(
            SheetTkoPackageService::deserialize(&fixture(&manifest, CONTENT)),
            Err(expected)
        );
    }
}

#[test]
fn sheet_tko_rejects_duplicate_cell_and_unknown_content() {
    let content = CONTENT.replace(
        "    cells: []",
        "    cells:\n      - address: {row: 0, column: 0}\n        value: {kind: boolean, boolean: true}\n      - address: {row: 0, column: 0}\n        value: {kind: boolean, boolean: false}",
    );
    assert_eq!(
        SheetTkoPackageService::deserialize(&fixture(MANIFEST, &content)),
        Err(SheetTkoPackageError::DuplicateRecord)
    );
    assert!(matches!(
        SheetTkoPackageService::deserialize(&fixture(
            MANIFEST,
            &format!("{CONTENT}unexpected: true\n"),
        )),
        Err(SheetTkoPackageError::Yaml(_))
    ));
}

#[test]
fn sheet_tko_rejects_unexpected_entry_and_corrupt_archive() {
    let bytes = TkoArchiveTool::encode(&[
        (TKO_MANIFEST_ENTRY, MANIFEST.as_bytes()),
        (TKO_SHEET_CONTENT_ENTRY, CONTENT.as_bytes()),
        ("extra.yml", b"unexpected"),
    ])
    .expect("archive");
    assert_eq!(
        SheetTkoPackageService::deserialize(&bytes),
        Err(SheetTkoPackageError::UnexpectedEntry)
    );
    assert!(matches!(
        SheetTkoPackageService::deserialize(b"not a ZIP"),
        Err(SheetTkoPackageError::Archive(_))
    ));
}

#[test]
fn native_load_preserves_identity_and_rejects_duplicate_or_corrupt_bytes() {
    let document = workbook();
    let bytes = SheetTkoPackageService::serialize(&document, "0.3.1").expect("serialize");
    let mut service = SheetService::new(
        InMemorySheetDocumentRepository::new(),
        SequentialSheetIdTool::new(),
    );
    assert_eq!(service.load_tko(&bytes).expect("load"), document);
    let worksheet_id = &document.worksheets[0].id;
    let changed = service
        .set_cell_by_a1(&document.id, worksheet_id, "A1", CellValue::Boolean(false))
        .expect("edit");
    assert_eq!(
        service.load_tko(&bytes),
        Err(SheetTkoPackageError::DocumentAlreadyLoaded)
    );
    assert!(service.load_tko(b"broken").is_err());
    assert_eq!(service.get_document(&document.id), Some(changed));
    let fresh = service.create_document("New");
    assert_ne!(fresh.id, document.id);
    assert!(service.get_document(&document.id).is_some());
}

#[test]
fn loaded_table_rule_and_chart_ids_are_not_overwritten() {
    let document = workbook();
    let bytes = SheetTkoPackageService::serialize(&document, "0.3.1").expect("serialize");
    let mut service = SheetService::new(
        InMemorySheetDocumentRepository::new(),
        SequentialSheetIdTool::new(),
    );
    service.load_tko(&bytes).expect("load");
    let worksheet = &document.worksheets[0].id;
    let range = SheetRange {
        start_row: 5,
        end_row: 6,
        start_column: 0,
        end_column: 1,
    };
    service
        .create_table(&document.id, worksheet, range)
        .expect("new table");
    service
        .create_conditional_format(
            &document.id,
            worksheet,
            range,
            SheetConditionalFormatCondition::NumberLessThan(0.0),
            SheetConditionalFormatStyle::Warning,
        )
        .expect("new rule");
    let updated = service
        .create_chart(&document.id, worksheet, ChartType::Line, "New", 5, 6, 0, 1)
        .expect("new chart");
    assert_eq!(updated.tables.len(), 2);
    assert_eq!(updated.conditional_formats.len(), 2);
    assert_eq!(updated.charts.len(), 2);
    for (id, item) in &document.tables {
        assert_eq!(updated.tables.get(id), Some(item));
    }
    for (id, item) in &document.conditional_formats {
        assert_eq!(updated.conditional_formats.get(id), Some(item));
    }
    for (id, item) in &document.charts {
        assert_eq!(updated.charts.get(id), Some(item));
    }
}

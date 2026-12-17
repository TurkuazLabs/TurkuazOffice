// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/tests/sheet_history_tests.rs
// Amac: Canonical Sheet undo/redo ve monotonic revision regression
// Modul - Test Rust
// Version: 0.1.0
// Aciklama: Cell, format, object, history limit ve session isolation
// Bagimli Oldugu Katman: Service -> Repo

use turkuaz_office_sheet::config::constants::{MAX_SHEET_HISTORY_ENTRIES, MAX_SHEET_REVISION};
use turkuaz_office_sheet::{
    CellFormat, CellValue, ChartType, InMemorySheetDocumentRepository, SequentialSheetIdTool,
    SheetConditionalFormatCondition, SheetConditionalFormatStyle, SheetError, SheetRange,
    SheetService, SheetTkoPackageError, SheetTkoPackageService,
};

type Service = SheetService<InMemorySheetDocumentRepository, SequentialSheetIdTool>;

fn service() -> Service {
    SheetService::new(
        InMemorySheetDocumentRepository::new(),
        SequentialSheetIdTool::new(),
    )
}

#[test]
fn cell_history_is_revision_guarded_and_new_edit_invalidates_redo() {
    let mut service = service();
    let doc = service.create_document("History");
    let ws = &doc.worksheets[0].id;
    assert_eq!(service.history_availability(&doc.id), Ok((false, false)));
    assert_eq!(
        service.undo(&doc.id, doc.revision),
        Err(SheetError::NothingToUndo)
    );
    let edited = service
        .set_cell_by_a1(&doc.id, ws, "A1", CellValue::Text("Türkçe".to_owned()))
        .expect("edit");
    assert_eq!(
        service.undo(&doc.id, doc.revision),
        Err(SheetError::RevisionConflict)
    );
    let undone = service.undo(&doc.id, edited.revision).expect("undo");
    assert_eq!(undone.worksheets, doc.worksheets);
    assert_eq!(undone.revision, edited.revision + 1);
    assert_eq!(service.history_availability(&doc.id), Ok((false, true)));
    let redone = service.redo(&doc.id, undone.revision).expect("redo");
    assert_eq!(redone.worksheets, edited.worksheets);
    assert_eq!(redone.revision, undone.revision + 1);
    let undone = service.undo(&doc.id, redone.revision).expect("undo");
    let noop = service.clear_cell_by_a1(&doc.id, ws, "A1").expect("no-op");
    assert_eq!(noop, undone);
    assert!(service.set_formula_by_a1(&doc.id, ws, "A1", "=+").is_err());
    assert_eq!(service.history_availability(&doc.id), Ok((false, true)));
    let changed = service
        .set_cell_by_a1(&doc.id, ws, "A1", CellValue::Boolean(true))
        .expect("new edit");
    assert_eq!(
        service.redo(&doc.id, changed.revision),
        Err(SheetError::NothingToRedo)
    );
}

#[test]
fn format_formula_and_object_deltas_restore_exact_content() {
    let mut service = service();
    let doc = service.create_document("Objects");
    let ws = &doc.worksheets[0].id;
    let range = SheetRange {
        start_row: 0,
        end_row: 2,
        start_column: 0,
        end_column: 1,
    };
    service
        .set_formula_by_a1(&doc.id, ws, "B2", "=1+2")
        .expect("formula");
    service
        .set_cell_format_by_a1(
            &doc.id,
            ws,
            "B2",
            CellFormat {
                bold: true,
                ..CellFormat::default()
            },
        )
        .expect("format");
    service.create_table(&doc.id, ws, range).expect("table");
    service
        .create_conditional_format(
            &doc.id,
            ws,
            range,
            SheetConditionalFormatCondition::NumberGreaterThan(2.0),
            SheetConditionalFormatStyle::Success,
        )
        .expect("rule");
    let complete = service
        .create_chart(&doc.id, ws, ChartType::Bar, "Chart", 0, 2, 0, 1)
        .expect("chart");
    let table = complete.tables.keys().next().expect("table id");
    let rule = complete.conditional_formats.keys().next().expect("rule id");
    let chart = complete.charts.keys().next().expect("chart id");
    service.remove_table(&doc.id, table).expect("remove table");
    service
        .remove_conditional_format(&doc.id, rule)
        .expect("remove rule");
    let mut state = service.remove_chart(&doc.id, chart).expect("remove chart");
    for _ in 0..3 {
        state = service.undo(&doc.id, state.revision).expect("restore");
    }
    let mut expected = complete.clone();
    expected.revision = state.revision;
    assert_eq!(state, expected);
    for _ in 0..5 {
        state = service.undo(&doc.id, state.revision).expect("undo");
    }
    let mut empty = doc.clone();
    empty.revision = state.revision;
    assert_eq!(state, empty);
    for _ in 0..5 {
        state = service.redo(&doc.id, state.revision).expect("redo");
    }
    expected.revision = state.revision;
    assert_eq!(state, expected);
}

#[test]
fn history_is_bounded_and_cleared_by_close_reopen() {
    let mut service = service();
    let doc = service.create_document("Bounded");
    let ws = &doc.worksheets[0].id;
    let mut state = doc.clone();
    for index in 0..=MAX_SHEET_HISTORY_ENTRIES {
        state = service
            .set_cell_by_a1(&doc.id, ws, "A1", CellValue::Text(index.to_string()))
            .expect("edit");
    }
    for _ in 0..MAX_SHEET_HISTORY_ENTRIES {
        state = service.undo(&doc.id, state.revision).expect("undo");
    }
    assert_eq!(
        service.undo(&doc.id, state.revision),
        Err(SheetError::NothingToUndo)
    );
    let bytes = SheetTkoPackageService::serialize(&state, "0.3.1").expect("serialize");
    service.close_document(&doc.id);
    let restored = service.load_tko(&bytes).expect("reopen");
    assert_eq!(restored, state);
    assert_eq!(service.history_availability(&doc.id), Ok((false, false)));
}

#[test]
fn revision_overflow_never_commits_a_mutation() {
    let mut service = service();
    let mut doc = service.create_document("Revision");
    service.close_document(&doc.id);
    doc.revision = MAX_SHEET_REVISION + 1;
    assert_eq!(
        SheetTkoPackageService::serialize(&doc, "0.3.1"),
        Err(SheetTkoPackageError::RevisionOutOfRange)
    );
    doc.revision = MAX_SHEET_REVISION;
    let bytes = SheetTkoPackageService::serialize(&doc, "0.3.1").expect("serialize");
    service.load_tko(&bytes).expect("load");
    assert_eq!(
        service.set_cell_by_a1(
            &doc.id,
            &doc.worksheets[0].id,
            "A1",
            CellValue::Boolean(true),
        ),
        Err(SheetError::RevisionExhausted)
    );
    assert_eq!(service.get_document(&doc.id), Some(doc));
}

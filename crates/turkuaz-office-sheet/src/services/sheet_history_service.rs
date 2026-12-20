// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/src/services/sheet_history_service.rs
// Amac: Sheet icin sinirli tersinir canonical degisiklik gecmisi
// Modul - Service Rust
// Version: 0.1.0
// Aciklama: Tam workbook snapshot yerine tek mutation delta saklar
// Bagimli Oldugu Katman: Service -> Config

use std::collections::{BTreeMap, VecDeque};

use crate::config::constants::MAX_SHEET_HISTORY_ENTRIES;
use crate::services::sheet_service::SheetError;
use crate::services::sheet_types::{
    CellAddress, CellFormat, CellValue, ChartId, ConditionalFormatRuleId, SheetChart,
    SheetConditionalFormatRule, SheetDocument, SheetTable, TableId, WorksheetId,
};

#[derive(Clone)]
pub(super) enum SheetEdit {
    Cell(WorksheetId, CellAddress, Option<CellValue>),
    Cells(WorksheetId, BTreeMap<CellAddress, Option<CellValue>>),
    Format(WorksheetId, CellAddress, Option<CellFormat>, bool),
    Table(TableId, Option<SheetTable>),
    Rule(ConditionalFormatRuleId, Option<SheetConditionalFormatRule>),
    Chart(ChartId, Option<SheetChart>),
}

fn exchange<K: Ord + Clone, V>(map: &mut BTreeMap<K, V>, key: &K, value: Option<V>) -> Option<V> {
    match value {
        Some(value) => map.insert(key.clone(), value),
        None => map.remove(key),
    }
}

impl SheetEdit {
    fn apply(self, document: &mut SheetDocument) -> Result<Self, SheetError> {
        Ok(match self {
            Self::Cell(id, address, value) => {
                let worksheet = document
                    .worksheets
                    .iter_mut()
                    .find(|sheet| sheet.id == id)
                    .ok_or(SheetError::WorksheetNotFound)?;
                let previous = exchange(&mut worksheet.cells, &address, value);
                Self::Cell(id, address, previous)
            }
            Self::Cells(id, values) => {
                let worksheet = document
                    .worksheets
                    .iter_mut()
                    .find(|sheet| sheet.id == id)
                    .ok_or(SheetError::WorksheetNotFound)?;
                let previous = values
                    .into_iter()
                    .map(|(address, value)| {
                        let previous = exchange(&mut worksheet.cells, &address, value);
                        (address, previous)
                    })
                    .collect();
                Self::Cells(id, previous)
            }
            Self::Format(id, address, value, group_present) => {
                let previous_group = document.cell_formats.contains_key(&id);
                let previous = if group_present {
                    exchange(
                        document.cell_formats.entry(id.clone()).or_default(),
                        &address,
                        value,
                    )
                } else {
                    document
                        .cell_formats
                        .remove(&id)
                        .and_then(|mut group| group.remove(&address))
                };
                Self::Format(id, address, previous, previous_group)
            }
            Self::Table(id, value) => {
                let previous = exchange(&mut document.tables, &id, value);
                Self::Table(id, previous)
            }
            Self::Rule(id, value) => {
                let previous = exchange(&mut document.conditional_formats, &id, value);
                Self::Rule(id, previous)
            }
            Self::Chart(id, value) => {
                let previous = exchange(&mut document.charts, &id, value);
                Self::Chart(id, previous)
            }
        })
    }
}

#[derive(Default)]
pub(super) struct SheetHistory {
    undo: VecDeque<SheetEdit>,
    redo: VecDeque<SheetEdit>,
}

impl SheetHistory {
    pub fn record(&mut self, inverse: SheetEdit) {
        self.redo.clear();
        if self.undo.len() >= MAX_SHEET_HISTORY_ENTRIES {
            self.undo.pop_front();
        }
        self.undo.push_back(inverse);
    }

    pub fn step(&mut self, document: &mut SheetDocument, redo: bool) -> Result<(), SheetError> {
        let (source, target, empty_error) = if redo {
            (&mut self.redo, &mut self.undo, SheetError::NothingToRedo)
        } else {
            (&mut self.undo, &mut self.redo, SheetError::NothingToUndo)
        };
        let edit = source.back().cloned().ok_or(empty_error)?;
        let inverse = edit.apply(document)?;
        source.pop_back();
        target.push_back(inverse);
        Ok(())
    }

    pub fn availability(&self) -> (bool, bool) {
        (!self.undo.is_empty(), !self.redo.is_empty())
    }
}

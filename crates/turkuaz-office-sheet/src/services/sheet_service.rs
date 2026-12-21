// # 📄 Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/src/services/sheet_service.rs
// # 📌 Amac: Sheet document yasam dongusu, cell validation, table object, conditional formatting, function library, formula evaluation, range summary ve sparse mutation business kurallarini yonetir
// # 📌 Modul - FileType: Service - Rust
// Version: 0.8.0
// Aciklama: Default worksheet, cell set/get/clear ve same-sheet formula/function evaluation kurallarini Repo/Tool uzerinden koordine eder
// Bagimli Oldugu Katman: Service -> Repo -> Tool

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use turkuaz_office_core::config::constants::DEFAULT_DOCUMENT_TITLE;
use turkuaz_office_core::{DocumentId, DocumentSchemaVersion};

use crate::config::constants::{
    DEFAULT_TABLE_NAME_PREFIX, DEFAULT_WORKSHEET_NAME, MAX_CELL_DECIMAL_PLACES,
    MAX_CELL_TEXT_LENGTH, MAX_CHART_POINTS, MAX_CHART_TITLE_LENGTH, MAX_CONDITIONAL_FORMAT_RULES,
    MAX_FORMULA_EVALUATION_DEPTH, MAX_FORMULA_RANGE_CELLS, MAX_SHEET_COLUMNS, MAX_SHEET_QUERY_ROWS,
    MAX_SHEET_REVISION, MAX_SHEET_ROWS,
};
use crate::repositories::sheet_document_repository::SheetDocumentRepository;
use crate::services::sheet_history_service::{SheetEdit, SheetHistory};
use crate::services::sheet_tko_service::{SheetTkoPackageError, SheetTkoPackageService};
use crate::services::sheet_types::{
    Cell, CellAddress, CellFormat, CellValue, ChartDataPoint, ChartId, ChartType,
    ConditionalFormatRuleId, FormulaCell, SheetChart, SheetConditionalFormatCondition,
    SheetConditionalFormatMatch, SheetConditionalFormatRule, SheetConditionalFormatStyle,
    SheetDocument, SheetFilter, SheetFilterCondition, SheetRange, SheetRangeSummary, SheetSort,
    SheetSortDirection, SheetTable, TableId, Worksheet, WorksheetId,
};
use crate::tools::cell_reference_tool::CellReferenceTool;
use crate::tools::formula_tool::{
    FormulaBinaryOperator, FormulaComparisonOperator, FormulaExpression, FormulaFunction,
    FormulaTool, FormulaUnaryOperator,
};
use crate::tools::sheet_id_tool::SheetIdTool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetError {
    DocumentNotFound,
    RevisionConflict,
    RevisionExhausted,
    NothingToUndo,
    NothingToRedo,
    WorksheetNotFound,
    InvalidCellReference,
    CellOutOfBounds,
    CellTextTooLong,
    CellNumberNotFinite,
    InvalidFormula,
    FormulaCycle,
    FormulaDepthExceeded,
    FormulaDivisionByZero,
    FormulaNonNumericReference,
    FormulaRangeNotAllowed,
    FormulaRangeTooLarge,
    FormulaResultNotFinite,
    InvalidCellFormat,
    InvalidRange,
    QueryTooLarge,
    InvalidFilter,
    ConditionalFormatRuleNotFound,
    InvalidConditionalFormat,
    ConditionalFormatLimitExceeded,
    TableNotFound,
    InvalidTableRange,
    TableRangeOverlap,
    ChartNotFound,
    InvalidChartTitle,
    InvalidChartRange,
    ChartTooManyPoints,
    ChartCategoryNotText,
    ChartValueNotNumeric,
}

pub struct SheetService<R, I>
where
    R: SheetDocumentRepository,
    I: SheetIdTool,
{
    repository: R,
    id_tool: I,
    histories: HashMap<DocumentId, SheetHistory>,
}

impl<R, I> SheetService<R, I>
where
    R: SheetDocumentRepository,
    I: SheetIdTool,
{
    pub fn new(repository: R, id_tool: I) -> Self {
        Self {
            repository,
            id_tool,
            histories: HashMap::new(),
        }
    }

    pub fn create_document(&mut self, title: impl Into<String>) -> SheetDocument {
        let raw_title = title.into();
        let normalized_title = raw_title.trim();
        let title = if normalized_title.is_empty() {
            DEFAULT_DOCUMENT_TITLE.to_owned()
        } else {
            normalized_title.to_owned()
        };

        let id = loop {
            let candidate = self.id_tool.next_document_id();
            if self.repository.find(&candidate).is_none() {
                break candidate;
            }
        };
        let document = SheetDocument {
            id,
            title,
            schema_version: DocumentSchemaVersion::current(),
            revision: 0,
            worksheets: vec![Worksheet {
                id: self.id_tool.next_worksheet_id(),
                name: DEFAULT_WORKSHEET_NAME.to_owned(),
                cells: BTreeMap::new(),
            }],
            cell_formats: BTreeMap::new(),
            conditional_formats: BTreeMap::new(),
            tables: BTreeMap::new(),
            charts: BTreeMap::new(),
        };
        self.repository.save(document.clone());
        document
    }

    /// Load only fully validated native bytes; never replace an existing document implicitly.
    pub fn load_tko(&mut self, bytes: &[u8]) -> Result<SheetDocument, SheetTkoPackageError> {
        let document = SheetTkoPackageService::deserialize(bytes)?;
        if self.repository.find(&document.id).is_some() {
            return Err(SheetTkoPackageError::DocumentAlreadyLoaded);
        }
        self.repository.save(document.clone());
        Ok(document)
    }

    pub fn close_document(&mut self, id: &DocumentId) {
        self.repository.remove(id);
        self.histories.remove(id);
    }

    pub fn get_document(&self, id: &DocumentId) -> Option<SheetDocument> {
        self.repository.find(id)
    }

    fn commit_edit(
        &mut self,
        mut document: SheetDocument,
        inverse: SheetEdit,
    ) -> Result<SheetDocument, SheetError> {
        document.revision = document
            .revision
            .checked_add(1)
            .filter(|revision| *revision <= MAX_SHEET_REVISION)
            .ok_or(SheetError::RevisionExhausted)?;
        self.histories
            .entry(document.id.clone())
            .or_default()
            .record(inverse);
        self.repository.save(document.clone());
        Ok(document)
    }

    pub fn history_availability(&self, id: &DocumentId) -> Result<(bool, bool), SheetError> {
        if self.repository.find(id).is_none() {
            return Err(SheetError::DocumentNotFound);
        }
        Ok(self
            .histories
            .get(id)
            .map_or((false, false), SheetHistory::availability))
    }

    pub fn undo(
        &mut self,
        id: &DocumentId,
        expected_revision: u64,
    ) -> Result<SheetDocument, SheetError> {
        self.history_step(id, expected_revision, false)
    }

    pub fn redo(
        &mut self,
        id: &DocumentId,
        expected_revision: u64,
    ) -> Result<SheetDocument, SheetError> {
        self.history_step(id, expected_revision, true)
    }

    fn history_step(
        &mut self,
        id: &DocumentId,
        expected_revision: u64,
        redo: bool,
    ) -> Result<SheetDocument, SheetError> {
        let mut document = self
            .repository
            .find(id)
            .ok_or(SheetError::DocumentNotFound)?;
        if document.revision != expected_revision {
            return Err(SheetError::RevisionConflict);
        }
        let revision = document
            .revision
            .checked_add(1)
            .filter(|revision| *revision <= MAX_SHEET_REVISION)
            .ok_or(SheetError::RevisionExhausted)?;
        let empty = if redo {
            SheetError::NothingToRedo
        } else {
            SheetError::NothingToUndo
        };
        self.histories
            .get_mut(id)
            .ok_or(empty)?
            .step(&mut document, redo)?;
        document.revision = revision;
        self.repository.save(document.clone());
        Ok(document)
    }

    pub fn set_cell_by_a1(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        reference: &str,
        value: CellValue,
    ) -> Result<SheetDocument, SheetError> {
        let address =
            CellReferenceTool::parse(reference).map_err(|_| SheetError::InvalidCellReference)?;
        self.set_cell(document_id, worksheet_id, address, value)
    }

    pub fn set_formula_by_a1(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        reference: &str,
        expression: &str,
    ) -> Result<SheetDocument, SheetError> {
        let parsed = FormulaTool::parse(expression).map_err(|_| SheetError::InvalidFormula)?;
        self.set_cell_by_a1(
            document_id,
            worksheet_id,
            reference,
            CellValue::Formula(FormulaCell {
                expression: parsed.source,
            }),
        )
    }

    pub fn set_cell(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        address: CellAddress,
        value: CellValue,
    ) -> Result<SheetDocument, SheetError> {
        Self::validate_address(address)?;
        Self::validate_value(&value)?;

        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let worksheet = document
            .worksheets
            .iter_mut()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;

        if worksheet.cells.get(&address) == Some(&value) {
            return Ok(document);
        }

        let previous = worksheet.cells.insert(address, value);
        self.commit_edit(
            document,
            SheetEdit::Cell(worksheet_id.clone(), address, previous),
        )
    }

    // @dev-id TO-COLLAB-003
    // @purpose Commit a leased cell batch through canonical validation/history.
    // @reason A rejected paste must not leave a partial edit or undo entry.
    // @contract Every cell baseline is checked before any repository mutation.
    #[cfg(test)]
    pub(super) fn apply_cell_batch(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        expected: &BTreeMap<CellAddress, Option<CellValue>>,
        changes: BTreeMap<CellAddress, Option<CellValue>>,
    ) -> Result<SheetDocument, SheetError> {
        self.apply_cell_batch_with(document_id, worksheet_id, expected, changes, |_, _| {
            Ok(())
        })
    }

    pub(super) fn apply_cell_batch_with<E: From<SheetError>>(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        expected: &BTreeMap<CellAddress, Option<CellValue>>,
        changes: BTreeMap<CellAddress, Option<CellValue>>,
        before_publish: impl FnOnce(&SheetDocument, u64) -> Result<(), E>,
    ) -> Result<SheetDocument, E> {
        if !expected.keys().eq(changes.keys()) {
            return Err(SheetError::RevisionConflict.into());
        }
        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let worksheet = document
            .worksheets
            .iter_mut()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;
        for (address, value) in &changes {
            Self::validate_address(*address)?;
            if let Some(value) = value {
                Self::validate_value(value)?;
            }
            if worksheet.cells.get(address) != expected[address].as_ref() {
                return Err(SheetError::RevisionConflict.into());
            }
        }
        let mut inverse = BTreeMap::new();
        for (address, value) in changes {
            if worksheet.cells.get(&address) == value.as_ref() {
                continue;
            }
            let previous = match value {
                Some(value) => worksheet.cells.insert(address, value),
                None => worksheet.cells.remove(&address),
            };
            inverse.insert(address, previous);
        }
        let base_revision = document.revision;
        if !inverse.is_empty() {
            document.revision = base_revision
                .checked_add(1)
                .filter(|revision| *revision <= MAX_SHEET_REVISION)
                .ok_or(SheetError::RevisionExhausted)?;
        }
        // Write-ahead boundary: no canonical state or history is modified
        // until the caller confirms durable publication (including no-ops).
        before_publish(&document, base_revision)?;
        if !inverse.is_empty() {
            self.histories
                .entry(document.id.clone())
                .or_default()
                .record(SheetEdit::Cells(worksheet_id.clone(), inverse));
            self.repository.save(document.clone());
        }
        Ok(document)
    }

    pub fn clear_cell_by_a1(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        reference: &str,
    ) -> Result<SheetDocument, SheetError> {
        let address =
            CellReferenceTool::parse(reference).map_err(|_| SheetError::InvalidCellReference)?;
        self.clear_cell(document_id, worksheet_id, address)
    }

    pub fn clear_cell(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        address: CellAddress,
    ) -> Result<SheetDocument, SheetError> {
        Self::validate_address(address)?;
        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let worksheet = document
            .worksheets
            .iter_mut()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;

        if let Some(previous) = worksheet.cells.remove(&address) {
            return self.commit_edit(
                document,
                SheetEdit::Cell(worksheet_id.clone(), address, Some(previous)),
            );
        }
        Ok(document)
    }

    pub fn cell_by_a1(
        &self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        reference: &str,
    ) -> Result<Option<Cell>, SheetError> {
        let address =
            CellReferenceTool::parse(reference).map_err(|_| SheetError::InvalidCellReference)?;
        self.cell(document_id, worksheet_id, address)
    }

    pub fn cell(
        &self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        address: CellAddress,
    ) -> Result<Option<Cell>, SheetError> {
        Self::validate_address(address)?;
        let document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let worksheet = document
            .worksheets
            .iter()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;
        Ok(worksheet
            .cells
            .get(&address)
            .cloned()
            .map(|value| Cell { address, value }))
    }

    pub fn evaluated_cell_by_a1(
        &self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        reference: &str,
    ) -> Result<Option<Cell>, SheetError> {
        let address =
            CellReferenceTool::parse(reference).map_err(|_| SheetError::InvalidCellReference)?;
        self.evaluated_cell(document_id, worksheet_id, address)
    }

    pub fn evaluated_cell(
        &self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        address: CellAddress,
    ) -> Result<Option<Cell>, SheetError> {
        Self::validate_address(address)?;
        let document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let worksheet = document
            .worksheets
            .iter()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;

        let Some(value) = worksheet.cells.get(&address) else {
            return Ok(None);
        };

        let value = Self::evaluate_value(worksheet, address, value, &mut BTreeSet::new(), 0)?;
        Ok(Some(Cell { address, value }))
    }

    pub fn set_cell_format_by_a1(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        reference: &str,
        format: CellFormat,
    ) -> Result<SheetDocument, SheetError> {
        let address =
            CellReferenceTool::parse(reference).map_err(|_| SheetError::InvalidCellReference)?;
        self.set_cell_format(document_id, worksheet_id, address, format)
    }

    pub fn set_cell_format(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        address: CellAddress,
        format: CellFormat,
    ) -> Result<SheetDocument, SheetError> {
        Self::validate_address(address)?;
        Self::validate_format(format)?;

        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        if !document
            .worksheets
            .iter()
            .any(|worksheet| &worksheet.id == worksheet_id)
        {
            return Err(SheetError::WorksheetNotFound);
        }

        let current = document
            .cell_formats
            .get(worksheet_id)
            .and_then(|formats| formats.get(&address))
            .copied()
            .unwrap_or_default();
        if current == format {
            return Ok(document);
        }

        let inverse = SheetEdit::Format(
            worksheet_id.clone(),
            address,
            document
                .cell_formats
                .get(worksheet_id)
                .and_then(|formats| formats.get(&address))
                .copied(),
            document.cell_formats.contains_key(worksheet_id),
        );
        if format == CellFormat::default() {
            let remove_worksheet_entry =
                if let Some(formats) = document.cell_formats.get_mut(worksheet_id) {
                    formats.remove(&address);
                    formats.is_empty()
                } else {
                    false
                };
            if remove_worksheet_entry {
                document.cell_formats.remove(worksheet_id);
            }
        } else {
            document
                .cell_formats
                .entry(worksheet_id.clone())
                .or_default()
                .insert(address, format);
        }

        self.commit_edit(document, inverse)
    }

    pub fn cell_format_by_a1(
        &self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        reference: &str,
    ) -> Result<CellFormat, SheetError> {
        let address =
            CellReferenceTool::parse(reference).map_err(|_| SheetError::InvalidCellReference)?;
        self.cell_format(document_id, worksheet_id, address)
    }

    pub fn cell_format(
        &self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        address: CellAddress,
    ) -> Result<CellFormat, SheetError> {
        Self::validate_address(address)?;
        let document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        if !document
            .worksheets
            .iter()
            .any(|worksheet| &worksheet.id == worksheet_id)
        {
            return Err(SheetError::WorksheetNotFound);
        }
        Ok(document
            .cell_formats
            .get(worksheet_id)
            .and_then(|formats| formats.get(&address))
            .copied()
            .unwrap_or_default())
    }

    pub fn create_table(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        range: SheetRange,
    ) -> Result<SheetDocument, SheetError> {
        Self::validate_table_range(range)?;

        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        if !document
            .worksheets
            .iter()
            .any(|worksheet| &worksheet.id == worksheet_id)
        {
            return Err(SheetError::WorksheetNotFound);
        }
        if document.tables.values().any(|table| {
            &table.worksheet_id == worksheet_id && Self::ranges_overlap(table.range, range)
        }) {
            return Err(SheetError::TableRangeOverlap);
        }

        let id = loop {
            let candidate = self.id_tool.next_table_id();
            if !document.tables.contains_key(&candidate) {
                break candidate;
            }
        };
        let table = SheetTable {
            id,
            worksheet_id: worksheet_id.clone(),
            name: Self::next_table_name(&document),
            range,
        };
        let inverse = SheetEdit::Table(table.id.clone(), None);
        document.tables.insert(table.id.clone(), table);
        self.commit_edit(document, inverse)
    }

    pub fn remove_table(
        &mut self,
        document_id: &DocumentId,
        table_id: &TableId,
    ) -> Result<SheetDocument, SheetError> {
        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let previous = document
            .tables
            .remove(table_id)
            .ok_or(SheetError::TableNotFound)?;
        self.commit_edit(document, SheetEdit::Table(table_id.clone(), Some(previous)))
    }

    pub fn create_conditional_format(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        range: SheetRange,
        condition: SheetConditionalFormatCondition,
        style: SheetConditionalFormatStyle,
    ) -> Result<SheetDocument, SheetError> {
        Self::validate_range(range).map_err(|_| SheetError::InvalidConditionalFormat)?;
        Self::validate_conditional_format_condition(&condition)?;

        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        if !document
            .worksheets
            .iter()
            .any(|worksheet| &worksheet.id == worksheet_id)
        {
            return Err(SheetError::WorksheetNotFound);
        }
        if document.conditional_formats.len() >= MAX_CONDITIONAL_FORMAT_RULES {
            return Err(SheetError::ConditionalFormatLimitExceeded);
        }

        let priority = document
            .conditional_formats
            .values()
            .map(|rule| rule.priority)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let id = loop {
            let candidate = self.id_tool.next_conditional_format_rule_id();
            if !document.conditional_formats.contains_key(&candidate) {
                break candidate;
            }
        };
        let rule = SheetConditionalFormatRule {
            id,
            worksheet_id: worksheet_id.clone(),
            range,
            condition,
            style,
            priority,
        };
        let inverse = SheetEdit::Rule(rule.id.clone(), None);
        document.conditional_formats.insert(rule.id.clone(), rule);
        self.commit_edit(document, inverse)
    }

    pub fn remove_conditional_format(
        &mut self,
        document_id: &DocumentId,
        rule_id: &ConditionalFormatRuleId,
    ) -> Result<SheetDocument, SheetError> {
        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let previous = document
            .conditional_formats
            .remove(rule_id)
            .ok_or(SheetError::ConditionalFormatRuleNotFound)?;
        self.commit_edit(document, SheetEdit::Rule(rule_id.clone(), Some(previous)))
    }

    pub fn conditional_format_matches(
        &self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        range: SheetRange,
    ) -> Result<Vec<SheetConditionalFormatMatch>, SheetError> {
        Self::validate_range(range)?;

        let document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let worksheet = document
            .worksheets
            .iter()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;

        let mut rules = document
            .conditional_formats
            .values()
            .filter(|rule| {
                &rule.worksheet_id == worksheet_id && Self::ranges_overlap(rule.range, range)
            })
            .collect::<Vec<_>>();
        rules.sort_by_key(|rule| rule.priority);

        let mut matched = BTreeMap::<CellAddress, SheetConditionalFormatStyle>::new();
        for rule in rules {
            for (address, value) in &worksheet.cells {
                if !Self::address_in_range(*address, rule.range)
                    || !Self::address_in_range(*address, range)
                    || matched.contains_key(address)
                {
                    continue;
                }

                let Ok(evaluated) =
                    Self::evaluate_value(worksheet, *address, value, &mut BTreeSet::new(), 0)
                else {
                    continue;
                };
                if Self::matches_conditional_format(&evaluated, &rule.condition) {
                    matched.insert(*address, rule.style);
                }
            }
        }

        Ok(matched
            .into_iter()
            .map(|(address, style)| SheetConditionalFormatMatch { address, style })
            .collect())
    }

    pub fn range_summary(
        &self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        range: SheetRange,
    ) -> Result<SheetRangeSummary, SheetError> {
        Self::validate_range(range)?;

        let document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let worksheet = document
            .worksheets
            .iter()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;

        let mut count = 0_usize;
        let mut numeric_count = 0_usize;
        let mut sum = 0.0_f64;

        for (address, value) in &worksheet.cells {
            if address.row < range.start_row
                || address.row > range.end_row
                || address.column < range.start_column
                || address.column > range.end_column
            {
                continue;
            }

            count = count.saturating_add(1);
            let evaluated =
                Self::evaluate_value(worksheet, *address, value, &mut BTreeSet::new(), 0)?;
            if let CellValue::Number(number) = evaluated {
                numeric_count = numeric_count.saturating_add(1);
                sum += number;
            }
        }

        let average = (numeric_count > 0).then(|| sum / numeric_count as f64);
        Ok(SheetRangeSummary {
            count,
            numeric_count,
            sum,
            average,
        })
    }

    pub fn query_rows(
        &self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        range: SheetRange,
        filter: Option<&SheetFilter>,
        sort: Option<SheetSort>,
    ) -> Result<Vec<u32>, SheetError> {
        Self::validate_range(range)?;
        if let Some(filter) = filter {
            Self::validate_filter(range, filter)?;
        }
        if let Some(sort) = sort
            && (sort.column < range.start_column || sort.column > range.end_column)
        {
            return Err(SheetError::InvalidRange);
        }

        let document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let worksheet = document
            .worksheets
            .iter()
            .find(|worksheet| &worksheet.id == worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;

        let mut rows = worksheet
            .cells
            .keys()
            .filter(|address| {
                address.row >= range.start_row
                    && address.row <= range.end_row
                    && address.column >= range.start_column
                    && address.column <= range.end_column
            })
            .map(|address| address.row)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();

        if let Some(filter) = filter {
            let mut filtered = Vec::with_capacity(rows.len());
            for row in rows {
                let address = CellAddress {
                    row,
                    column: filter.column,
                };
                let value = Self::query_value(worksheet, address)?;
                if Self::matches_filter(value.as_ref(), &filter.condition) {
                    filtered.push(row);
                }
            }
            rows = filtered;
        }

        if let Some(sort) = sort {
            let mut keyed = Vec::with_capacity(rows.len());
            for row in rows {
                let address = CellAddress {
                    row,
                    column: sort.column,
                };
                keyed.push((row, Self::query_value(worksheet, address)?));
            }
            keyed.sort_by(|left, right| {
                let order = Self::compare_query_values(left.1.as_ref(), right.1.as_ref());
                let order = match sort.direction {
                    SheetSortDirection::Ascending => order,
                    SheetSortDirection::Descending => order.reverse(),
                };
                order.then_with(|| left.0.cmp(&right.0))
            });
            rows = keyed.into_iter().map(|(row, _)| row).collect();
        }

        Ok(rows)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_chart(
        &mut self,
        document_id: &DocumentId,
        worksheet_id: &WorksheetId,
        chart_type: ChartType,
        title: &str,
        start_row: u32,
        end_row: u32,
        category_column: u32,
        value_column: u32,
    ) -> Result<SheetDocument, SheetError> {
        Self::validate_chart_definition(title, start_row, end_row, category_column, value_column)?;

        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        if !document
            .worksheets
            .iter()
            .any(|worksheet| &worksheet.id == worksheet_id)
        {
            return Err(SheetError::WorksheetNotFound);
        }

        let id = loop {
            let candidate = self.id_tool.next_chart_id();
            if !document.charts.contains_key(&candidate) {
                break candidate;
            }
        };
        let chart = SheetChart {
            id,
            worksheet_id: worksheet_id.clone(),
            chart_type,
            title: title.trim().to_owned(),
            start_row,
            end_row,
            category_column,
            value_column,
        };
        let inverse = SheetEdit::Chart(chart.id.clone(), None);
        document.charts.insert(chart.id.clone(), chart);
        self.commit_edit(document, inverse)
    }

    pub fn remove_chart(
        &mut self,
        document_id: &DocumentId,
        chart_id: &ChartId,
    ) -> Result<SheetDocument, SheetError> {
        let mut document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let previous = document
            .charts
            .remove(chart_id)
            .ok_or(SheetError::ChartNotFound)?;
        self.commit_edit(document, SheetEdit::Chart(chart_id.clone(), Some(previous)))
    }

    pub fn chart_data(
        &self,
        document_id: &DocumentId,
        chart_id: &ChartId,
    ) -> Result<Vec<ChartDataPoint>, SheetError> {
        let document = self
            .repository
            .find(document_id)
            .ok_or(SheetError::DocumentNotFound)?;
        let chart = document
            .charts
            .get(chart_id)
            .ok_or(SheetError::ChartNotFound)?;
        let worksheet = document
            .worksheets
            .iter()
            .find(|worksheet| worksheet.id == chart.worksheet_id)
            .ok_or(SheetError::WorksheetNotFound)?;

        let mut points = Vec::new();
        for row in chart.start_row..=chart.end_row {
            let category_address = CellAddress {
                row,
                column: chart.category_column,
            };
            let value_address = CellAddress {
                row,
                column: chart.value_column,
            };
            let category = worksheet.cells.get(&category_address);
            let value = worksheet.cells.get(&value_address);

            if category.is_none() && value.is_none() {
                continue;
            }

            let category = match category {
                Some(CellValue::Text(text)) => text.clone(),
                _ => return Err(SheetError::ChartCategoryNotText),
            };
            let value = match value {
                Some(raw) => {
                    Self::evaluate_value(worksheet, value_address, raw, &mut BTreeSet::new(), 0)?
                }
                None => return Err(SheetError::ChartValueNotNumeric),
            };
            let CellValue::Number(value) = value else {
                return Err(SheetError::ChartValueNotNumeric);
            };
            points.push(ChartDataPoint { category, value });
        }
        Ok(points)
    }

    pub(crate) fn validate_chart_definition(
        title: &str,
        start_row: u32,
        end_row: u32,
        category_column: u32,
        value_column: u32,
    ) -> Result<(), SheetError> {
        let normalized_title = title.trim();
        if normalized_title.is_empty() || normalized_title.chars().count() > MAX_CHART_TITLE_LENGTH
        {
            return Err(SheetError::InvalidChartTitle);
        }
        if start_row > end_row
            || end_row >= MAX_SHEET_ROWS
            || category_column >= MAX_SHEET_COLUMNS
            || value_column >= MAX_SHEET_COLUMNS
            || category_column == value_column
        {
            return Err(SheetError::InvalidChartRange);
        }
        let point_count = u64::from(end_row)
            .saturating_sub(u64::from(start_row))
            .saturating_add(1);
        if point_count > MAX_CHART_POINTS as u64 {
            return Err(SheetError::ChartTooManyPoints);
        }
        Ok(())
    }

    fn query_value(
        worksheet: &Worksheet,
        address: CellAddress,
    ) -> Result<Option<CellValue>, SheetError> {
        let Some(value) = worksheet.cells.get(&address) else {
            return Ok(None);
        };
        Self::evaluate_value(worksheet, address, value, &mut BTreeSet::new(), 0).map(Some)
    }

    fn matches_filter(value: Option<&CellValue>, condition: &SheetFilterCondition) -> bool {
        match condition {
            SheetFilterCondition::NonEmpty => value.is_some(),
            SheetFilterCondition::TextContains(needle) => {
                matches!(value, Some(CellValue::Text(text)) if text.contains(needle))
            }
            SheetFilterCondition::NumberGreaterThan(limit) => {
                matches!(value, Some(CellValue::Number(number)) if number > limit)
            }
            SheetFilterCondition::NumberLessThan(limit) => {
                matches!(value, Some(CellValue::Number(number)) if number < limit)
            }
            SheetFilterCondition::BooleanEquals(expected) => {
                matches!(value, Some(CellValue::Boolean(value)) if value == expected)
            }
        }
    }

    fn compare_query_values(left: Option<&CellValue>, right: Option<&CellValue>) -> Ordering {
        let rank = |value: Option<&CellValue>| match value {
            None => 0_u8,
            Some(CellValue::Number(_)) => 1,
            Some(CellValue::Text(_)) => 2,
            Some(CellValue::Boolean(_)) => 3,
            Some(CellValue::Formula(_)) => 4,
        };

        match rank(left).cmp(&rank(right)) {
            Ordering::Equal => match (left, right) {
                (None, None) => Ordering::Equal,
                (Some(CellValue::Number(left)), Some(CellValue::Number(right))) => {
                    left.partial_cmp(right).unwrap_or(Ordering::Equal)
                }
                (Some(CellValue::Text(left)), Some(CellValue::Text(right))) => left.cmp(right),
                (Some(CellValue::Boolean(left)), Some(CellValue::Boolean(right))) => {
                    left.cmp(right)
                }
                (Some(CellValue::Formula(left)), Some(CellValue::Formula(right))) => {
                    left.expression.cmp(&right.expression)
                }
                _ => Ordering::Equal,
            },
            order => order,
        }
    }

    fn evaluate_value(
        worksheet: &Worksheet,
        address: CellAddress,
        value: &CellValue,
        stack: &mut BTreeSet<CellAddress>,
        depth: usize,
    ) -> Result<CellValue, SheetError> {
        match value {
            CellValue::Formula(formula) => {
                Self::evaluate_formula_numeric(worksheet, address, formula, stack, depth)
                    .map(CellValue::Number)
            }
            CellValue::Text(_) | CellValue::Number(_) | CellValue::Boolean(_) => Ok(value.clone()),
        }
    }

    fn evaluate_formula_numeric(
        worksheet: &Worksheet,
        address: CellAddress,
        formula: &FormulaCell,
        stack: &mut BTreeSet<CellAddress>,
        depth: usize,
    ) -> Result<f64, SheetError> {
        if depth >= MAX_FORMULA_EVALUATION_DEPTH {
            return Err(SheetError::FormulaDepthExceeded);
        }
        if !stack.insert(address) {
            return Err(SheetError::FormulaCycle);
        }

        let result = FormulaTool::parse(&formula.expression)
            .map_err(|_| SheetError::InvalidFormula)
            .and_then(|parsed| {
                Self::evaluate_expression(worksheet, &parsed.expression, stack, depth)
            });
        stack.remove(&address);
        result
    }

    fn evaluate_expression(
        worksheet: &Worksheet,
        expression: &FormulaExpression,
        stack: &mut BTreeSet<CellAddress>,
        depth: usize,
    ) -> Result<f64, SheetError> {
        let value = match expression {
            FormulaExpression::Number(value) => *value,
            FormulaExpression::Reference(address) => {
                Self::evaluate_reference_numeric(worksheet, *address, stack, depth)?
            }
            FormulaExpression::Range(_) => return Err(SheetError::FormulaRangeNotAllowed),
            FormulaExpression::Unary { operator, operand } => {
                let operand = Self::evaluate_expression(worksheet, operand, stack, depth)?;
                match operator {
                    FormulaUnaryOperator::Plus => operand,
                    FormulaUnaryOperator::Minus => -operand,
                }
            }
            FormulaExpression::Binary {
                operator,
                left,
                right,
            } => {
                let left = Self::evaluate_expression(worksheet, left, stack, depth)?;
                let right = Self::evaluate_expression(worksheet, right, stack, depth)?;
                match operator {
                    FormulaBinaryOperator::Add => left + right,
                    FormulaBinaryOperator::Subtract => left - right,
                    FormulaBinaryOperator::Multiply => left * right,
                    FormulaBinaryOperator::Divide => {
                        if right == 0.0 {
                            return Err(SheetError::FormulaDivisionByZero);
                        }
                        left / right
                    }
                }
            }
            FormulaExpression::Comparison {
                operator,
                left,
                right,
            } => {
                let left = Self::evaluate_expression(worksheet, left, stack, depth)?;
                let right = Self::evaluate_expression(worksheet, right, stack, depth)?;
                let matched = match operator {
                    FormulaComparisonOperator::Equal => left == right,
                    FormulaComparisonOperator::NotEqual => left != right,
                    FormulaComparisonOperator::GreaterThan => left > right,
                    FormulaComparisonOperator::GreaterThanOrEqual => left >= right,
                    FormulaComparisonOperator::LessThan => left < right,
                    FormulaComparisonOperator::LessThanOrEqual => left <= right,
                };
                if matched { 1.0 } else { 0.0 }
            }
            FormulaExpression::Function {
                function,
                arguments,
            } => Self::evaluate_function(worksheet, *function, arguments, stack, depth)?,
        };

        if !value.is_finite() {
            return Err(SheetError::FormulaResultNotFinite);
        }
        Ok(value)
    }

    fn evaluate_reference_numeric(
        worksheet: &Worksheet,
        address: CellAddress,
        stack: &mut BTreeSet<CellAddress>,
        depth: usize,
    ) -> Result<f64, SheetError> {
        match worksheet.cells.get(&address) {
            None => Ok(0.0),
            Some(CellValue::Number(value)) => Ok(*value),
            Some(CellValue::Formula(formula)) => Self::evaluate_formula_numeric(
                worksheet,
                address,
                formula,
                stack,
                depth.saturating_add(1),
            ),
            Some(CellValue::Text(_)) | Some(CellValue::Boolean(_)) => {
                Err(SheetError::FormulaNonNumericReference)
            }
        }
    }

    fn evaluate_function(
        worksheet: &Worksheet,
        function: FormulaFunction,
        arguments: &[FormulaExpression],
        stack: &mut BTreeSet<CellAddress>,
        depth: usize,
    ) -> Result<f64, SheetError> {
        if function == FormulaFunction::If {
            if arguments.len() != 3 {
                return Err(SheetError::InvalidFormula);
            }
            let condition = Self::evaluate_expression(worksheet, &arguments[0], stack, depth)?;
            let branch = if condition != 0.0 {
                &arguments[1]
            } else {
                &arguments[2]
            };
            return Self::evaluate_expression(worksheet, branch, stack, depth);
        }

        let values = Self::collect_aggregate_values(worksheet, arguments, stack, depth)?;
        match function {
            FormulaFunction::Sum => Ok(values.into_iter().sum()),
            FormulaFunction::Average => {
                if values.is_empty() {
                    return Err(SheetError::FormulaDivisionByZero);
                }
                let count = values.len() as f64;
                Ok(values.into_iter().sum::<f64>() / count)
            }
            FormulaFunction::Min => Ok(values.into_iter().reduce(f64::min).unwrap_or(0.0)),
            FormulaFunction::Max => Ok(values.into_iter().reduce(f64::max).unwrap_or(0.0)),
            FormulaFunction::If => unreachable!("IF handled before aggregate evaluation"),
        }
    }

    fn collect_aggregate_values(
        worksheet: &Worksheet,
        arguments: &[FormulaExpression],
        stack: &mut BTreeSet<CellAddress>,
        depth: usize,
    ) -> Result<Vec<f64>, SheetError> {
        let mut values = Vec::new();
        let mut expanded_cells = 0_usize;

        for argument in arguments {
            match argument {
                FormulaExpression::Range(range) => {
                    let rows = u64::from(range.end_row)
                        .saturating_sub(u64::from(range.start_row))
                        .saturating_add(1);
                    let columns = u64::from(range.end_column)
                        .saturating_sub(u64::from(range.start_column))
                        .saturating_add(1);
                    let area = rows
                        .checked_mul(columns)
                        .and_then(|value| usize::try_from(value).ok())
                        .ok_or(SheetError::FormulaRangeTooLarge)?;
                    expanded_cells = expanded_cells
                        .checked_add(area)
                        .ok_or(SheetError::FormulaRangeTooLarge)?;
                    if expanded_cells > MAX_FORMULA_RANGE_CELLS {
                        return Err(SheetError::FormulaRangeTooLarge);
                    }

                    for row in range.start_row..=range.end_row {
                        for column in range.start_column..=range.end_column {
                            Self::push_aggregate_cell_value(
                                worksheet,
                                CellAddress { row, column },
                                stack,
                                depth,
                                &mut values,
                            )?;
                        }
                    }
                }
                FormulaExpression::Reference(address) => {
                    expanded_cells = expanded_cells.saturating_add(1);
                    if expanded_cells > MAX_FORMULA_RANGE_CELLS {
                        return Err(SheetError::FormulaRangeTooLarge);
                    }
                    Self::push_aggregate_cell_value(
                        worksheet,
                        *address,
                        stack,
                        depth,
                        &mut values,
                    )?;
                }
                _ => values.push(Self::evaluate_expression(
                    worksheet, argument, stack, depth,
                )?),
            }
        }

        Ok(values)
    }

    fn push_aggregate_cell_value(
        worksheet: &Worksheet,
        address: CellAddress,
        stack: &mut BTreeSet<CellAddress>,
        depth: usize,
        values: &mut Vec<f64>,
    ) -> Result<(), SheetError> {
        match worksheet.cells.get(&address) {
            None | Some(CellValue::Text(_)) | Some(CellValue::Boolean(_)) => Ok(()),
            Some(CellValue::Number(value)) => {
                values.push(*value);
                Ok(())
            }
            Some(CellValue::Formula(formula)) => {
                values.push(Self::evaluate_formula_numeric(
                    worksheet,
                    address,
                    formula,
                    stack,
                    depth.saturating_add(1),
                )?);
                Ok(())
            }
        }
    }

    fn next_table_name(document: &SheetDocument) -> String {
        let mut index = document.tables.len().saturating_add(1);
        loop {
            let candidate = format!("{DEFAULT_TABLE_NAME_PREFIX}{index}");
            if document
                .tables
                .values()
                .all(|table| !table.name.eq_ignore_ascii_case(&candidate))
            {
                return candidate;
            }
            index = index.saturating_add(1);
        }
    }

    pub(crate) const fn ranges_overlap(left: SheetRange, right: SheetRange) -> bool {
        left.start_row <= right.end_row
            && right.start_row <= left.end_row
            && left.start_column <= right.end_column
            && right.start_column <= left.end_column
    }

    fn address_in_range(address: CellAddress, range: SheetRange) -> bool {
        address.row >= range.start_row
            && address.row <= range.end_row
            && address.column >= range.start_column
            && address.column <= range.end_column
    }

    pub(crate) fn validate_conditional_format_condition(
        condition: &SheetConditionalFormatCondition,
    ) -> Result<(), SheetError> {
        match condition {
            SheetConditionalFormatCondition::NumberGreaterThan(value)
            | SheetConditionalFormatCondition::NumberLessThan(value)
            | SheetConditionalFormatCondition::NumberEquals(value)
                if !value.is_finite() =>
            {
                Err(SheetError::InvalidConditionalFormat)
            }
            SheetConditionalFormatCondition::TextContains(text)
                if text.trim().is_empty() || text.chars().count() > MAX_CELL_TEXT_LENGTH =>
            {
                Err(SheetError::InvalidConditionalFormat)
            }
            _ => Ok(()),
        }
    }

    fn matches_conditional_format(
        value: &CellValue,
        condition: &SheetConditionalFormatCondition,
    ) -> bool {
        match (value, condition) {
            (
                CellValue::Number(value),
                SheetConditionalFormatCondition::NumberGreaterThan(limit),
            ) => value > limit,
            (CellValue::Number(value), SheetConditionalFormatCondition::NumberLessThan(limit)) => {
                value < limit
            }
            (CellValue::Number(value), SheetConditionalFormatCondition::NumberEquals(limit)) => {
                value == limit
            }
            (CellValue::Text(value), SheetConditionalFormatCondition::TextContains(needle)) => {
                value.to_lowercase().contains(&needle.to_lowercase())
            }
            _ => false,
        }
    }

    pub(crate) fn validate_table_range(range: SheetRange) -> Result<(), SheetError> {
        if range.start_row >= range.end_row {
            return Err(SheetError::InvalidTableRange);
        }
        Self::validate_range(range).map_err(|_| SheetError::InvalidTableRange)
    }

    pub(crate) fn validate_format(format: CellFormat) -> Result<(), SheetError> {
        if format
            .decimal_places
            .is_some_and(|places| places > MAX_CELL_DECIMAL_PLACES)
        {
            return Err(SheetError::InvalidCellFormat);
        }
        Ok(())
    }

    pub(crate) fn validate_range(range: SheetRange) -> Result<(), SheetError> {
        if range.start_row > range.end_row
            || range.start_column > range.end_column
            || range.end_row >= MAX_SHEET_ROWS
            || range.end_column >= MAX_SHEET_COLUMNS
        {
            return Err(SheetError::InvalidRange);
        }

        let row_count = u64::from(range.end_row)
            .saturating_sub(u64::from(range.start_row))
            .saturating_add(1);
        if row_count > MAX_SHEET_QUERY_ROWS as u64 {
            return Err(SheetError::QueryTooLarge);
        }
        Ok(())
    }

    fn validate_filter(range: SheetRange, filter: &SheetFilter) -> Result<(), SheetError> {
        if filter.column < range.start_column || filter.column > range.end_column {
            return Err(SheetError::InvalidRange);
        }
        match &filter.condition {
            SheetFilterCondition::TextContains(text)
                if text.chars().count() > MAX_CELL_TEXT_LENGTH =>
            {
                Err(SheetError::InvalidFilter)
            }
            SheetFilterCondition::NumberGreaterThan(value)
            | SheetFilterCondition::NumberLessThan(value)
                if !value.is_finite() =>
            {
                Err(SheetError::InvalidFilter)
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn validate_address(address: CellAddress) -> Result<(), SheetError> {
        if address.row >= MAX_SHEET_ROWS || address.column >= MAX_SHEET_COLUMNS {
            return Err(SheetError::CellOutOfBounds);
        }
        Ok(())
    }

    pub(crate) fn validate_value(value: &CellValue) -> Result<(), SheetError> {
        match value {
            CellValue::Text(text) if text.chars().count() > MAX_CELL_TEXT_LENGTH => {
                Err(SheetError::CellTextTooLong)
            }
            CellValue::Number(number) if !number.is_finite() => {
                Err(SheetError::CellNumberNotFinite)
            }
            CellValue::Formula(formula) => FormulaTool::parse(&formula.expression)
                .map(|_| ())
                .map_err(|_| SheetError::InvalidFormula),
            CellValue::Text(_) | CellValue::Number(_) | CellValue::Boolean(_) => Ok(()),
        }
    }
}

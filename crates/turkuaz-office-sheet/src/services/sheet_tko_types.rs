// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/src/services/sheet_tko_types.rs
// Amac: Sheet TKO v1 disk DTO ve canonical model donusumleri
// Modul - Service Rust
// Version: 0.1.0
// Aciklama: Sparse adres, typed value ve metadata icin strict DTO
// Bagimli Oldugu Katman: Service -> Tool

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use turkuaz_office_core::{DocumentId, DocumentSchemaVersion};

use crate::services::sheet_tko_service::SheetTkoPackageError;
use crate::services::sheet_types::{
    CellAddress, CellFormat, CellValue, ChartId, ChartType, ConditionalFormatRuleId, FormulaCell,
    HorizontalAlignment, SheetChart, SheetConditionalFormatCondition, SheetConditionalFormatRule,
    SheetConditionalFormatStyle, SheetDocument, SheetRange, SheetTable, TableId, Worksheet,
    WorksheetId,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SheetManifestDtoV1 {
    pub(super) format_version: u32,
    pub(super) schema_version: u32,
    pub(super) document_kind: String,
    pub(super) document_id: String,
    pub(super) revision: u64,
    pub(super) created_by_app_version: String,
    pub(super) required_capabilities: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SheetContentDtoV1 {
    id: String,
    title: String,
    schema_version: u32,
    revision: u64,
    worksheets: Vec<WorksheetDto>,
    cell_formats: Vec<FormatGroupDto>,
    conditional_formats: Vec<RuleDto>,
    tables: Vec<TableDto>,
    charts: Vec<ChartDto>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AddressDto {
    row: u32,
    column: u32,
}

impl From<CellAddress> for AddressDto {
    fn from(value: CellAddress) -> Self {
        Self {
            row: value.row,
            column: value.column,
        }
    }
}

impl From<AddressDto> for CellAddress {
    fn from(value: AddressDto) -> Self {
        Self {
            row: value.row,
            column: value.column,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RangeDto {
    start_row: u32,
    end_row: u32,
    start_column: u32,
    end_column: u32,
}

impl From<SheetRange> for RangeDto {
    fn from(value: SheetRange) -> Self {
        Self {
            start_row: value.start_row,
            end_row: value.end_row,
            start_column: value.start_column,
            end_column: value.end_column,
        }
    }
}

impl From<RangeDto> for SheetRange {
    fn from(value: RangeDto) -> Self {
        Self {
            start_row: value.start_row,
            end_row: value.end_row,
            start_column: value.start_column,
            end_column: value.end_column,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AlignmentDto {
    General,
    Left,
    Center,
    Right,
}

impl From<HorizontalAlignment> for AlignmentDto {
    fn from(value: HorizontalAlignment) -> Self {
        match value {
            HorizontalAlignment::General => Self::General,
            HorizontalAlignment::Left => Self::Left,
            HorizontalAlignment::Center => Self::Center,
            HorizontalAlignment::Right => Self::Right,
        }
    }
}

impl From<AlignmentDto> for HorizontalAlignment {
    fn from(value: AlignmentDto) -> Self {
        match value {
            AlignmentDto::General => Self::General,
            AlignmentDto::Left => Self::Left,
            AlignmentDto::Center => Self::Center,
            AlignmentDto::Right => Self::Right,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ChartTypeDto {
    Bar,
    Line,
    Pie,
}

impl From<ChartType> for ChartTypeDto {
    fn from(value: ChartType) -> Self {
        match value {
            ChartType::Bar => Self::Bar,
            ChartType::Line => Self::Line,
            ChartType::Pie => Self::Pie,
        }
    }
}

impl From<ChartTypeDto> for ChartType {
    fn from(value: ChartTypeDto) -> Self {
        match value {
            ChartTypeDto::Bar => Self::Bar,
            ChartTypeDto::Line => Self::Line,
            ChartTypeDto::Pie => Self::Pie,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StyleDto {
    Warning,
    Success,
    Accent,
}

impl From<SheetConditionalFormatStyle> for StyleDto {
    fn from(value: SheetConditionalFormatStyle) -> Self {
        match value {
            SheetConditionalFormatStyle::Warning => Self::Warning,
            SheetConditionalFormatStyle::Success => Self::Success,
            SheetConditionalFormatStyle::Accent => Self::Accent,
        }
    }
}

impl From<StyleDto> for SheetConditionalFormatStyle {
    fn from(value: StyleDto) -> Self {
        match value {
            StyleDto::Warning => Self::Warning,
            StyleDto::Success => Self::Success,
            StyleDto::Accent => Self::Accent,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatDto {
    bold: bool,
    italic: bool,
    underline: bool,
    horizontal_alignment: AlignmentDto,
    decimal_places: Option<u8>,
}

impl From<CellFormat> for FormatDto {
    fn from(value: CellFormat) -> Self {
        Self {
            bold: value.bold,
            italic: value.italic,
            underline: value.underline,
            horizontal_alignment: value.horizontal_alignment.into(),
            decimal_places: value.decimal_places,
        }
    }
}

impl From<FormatDto> for CellFormat {
    fn from(value: FormatDto) -> Self {
        Self {
            bold: value.bold,
            italic: value.italic,
            underline: value.underline,
            horizontal_alignment: value.horizontal_alignment.into(),
            decimal_places: value.decimal_places,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum ValueDto {
    Text { text: String },
    Number { number: f64 },
    Boolean { boolean: bool },
    Formula { expression: String },
}

impl From<CellValue> for ValueDto {
    fn from(value: CellValue) -> Self {
        match value {
            CellValue::Text(text) => Self::Text { text },
            CellValue::Number(number) => Self::Number { number },
            CellValue::Boolean(boolean) => Self::Boolean { boolean },
            CellValue::Formula(formula) => Self::Formula {
                expression: formula.expression,
            },
        }
    }
}

impl From<ValueDto> for CellValue {
    fn from(value: ValueDto) -> Self {
        match value {
            ValueDto::Text { text } => Self::Text(text),
            ValueDto::Number { number } => Self::Number(number),
            ValueDto::Boolean { boolean } => Self::Boolean(boolean),
            ValueDto::Formula { expression } => Self::Formula(FormulaCell { expression }),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ConditionDto {
    NumberGreaterThan { number: f64 },
    NumberLessThan { number: f64 },
    NumberEquals { number: f64 },
    TextContains { text: String },
}

impl From<SheetConditionalFormatCondition> for ConditionDto {
    fn from(value: SheetConditionalFormatCondition) -> Self {
        match value {
            SheetConditionalFormatCondition::NumberGreaterThan(number) => {
                Self::NumberGreaterThan { number }
            }
            SheetConditionalFormatCondition::NumberLessThan(number) => {
                Self::NumberLessThan { number }
            }
            SheetConditionalFormatCondition::NumberEquals(number) => Self::NumberEquals { number },
            SheetConditionalFormatCondition::TextContains(text) => Self::TextContains { text },
        }
    }
}

impl From<ConditionDto> for SheetConditionalFormatCondition {
    fn from(value: ConditionDto) -> Self {
        match value {
            ConditionDto::NumberGreaterThan { number } => Self::NumberGreaterThan(number),
            ConditionDto::NumberLessThan { number } => Self::NumberLessThan(number),
            ConditionDto::NumberEquals { number } => Self::NumberEquals(number),
            ConditionDto::TextContains { text } => Self::TextContains(text),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CellDto {
    address: AddressDto,
    value: ValueDto,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorksheetDto {
    id: String,
    name: String,
    cells: Vec<CellDto>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatEntryDto {
    address: AddressDto,
    format: FormatDto,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatGroupDto {
    worksheet_id: String,
    formats: Vec<FormatEntryDto>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TableDto {
    id: String,
    worksheet_id: String,
    name: String,
    range: RangeDto,
}

impl From<SheetTable> for TableDto {
    fn from(value: SheetTable) -> Self {
        Self {
            id: value.id.as_str().to_owned(),
            worksheet_id: value.worksheet_id.as_str().to_owned(),
            name: value.name,
            range: value.range.into(),
        }
    }
}

impl From<TableDto> for SheetTable {
    fn from(value: TableDto) -> Self {
        Self {
            id: TableId::new(value.id),
            worksheet_id: WorksheetId::new(value.worksheet_id),
            name: value.name,
            range: value.range.into(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleDto {
    id: String,
    worksheet_id: String,
    range: RangeDto,
    condition: ConditionDto,
    style: StyleDto,
    priority: u32,
}

impl From<SheetConditionalFormatRule> for RuleDto {
    fn from(value: SheetConditionalFormatRule) -> Self {
        Self {
            id: value.id.as_str().to_owned(),
            worksheet_id: value.worksheet_id.as_str().to_owned(),
            range: value.range.into(),
            condition: value.condition.into(),
            style: value.style.into(),
            priority: value.priority,
        }
    }
}

impl From<RuleDto> for SheetConditionalFormatRule {
    fn from(value: RuleDto) -> Self {
        Self {
            id: ConditionalFormatRuleId::new(value.id),
            worksheet_id: WorksheetId::new(value.worksheet_id),
            range: value.range.into(),
            condition: value.condition.into(),
            style: value.style.into(),
            priority: value.priority,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChartDto {
    id: String,
    worksheet_id: String,
    chart_type: ChartTypeDto,
    title: String,
    start_row: u32,
    end_row: u32,
    category_column: u32,
    value_column: u32,
}

impl From<SheetChart> for ChartDto {
    fn from(value: SheetChart) -> Self {
        Self {
            id: value.id.as_str().to_owned(),
            worksheet_id: value.worksheet_id.as_str().to_owned(),
            chart_type: value.chart_type.into(),
            title: value.title,
            start_row: value.start_row,
            end_row: value.end_row,
            category_column: value.category_column,
            value_column: value.value_column,
        }
    }
}

impl From<ChartDto> for SheetChart {
    fn from(value: ChartDto) -> Self {
        Self {
            id: ChartId::new(value.id),
            worksheet_id: WorksheetId::new(value.worksheet_id),
            chart_type: value.chart_type.into(),
            title: value.title,
            start_row: value.start_row,
            end_row: value.end_row,
            category_column: value.category_column,
            value_column: value.value_column,
        }
    }
}

fn unique_map<K: Ord, V>(
    entries: impl IntoIterator<Item = (K, V)>,
) -> Result<BTreeMap<K, V>, SheetTkoPackageError> {
    let mut map = BTreeMap::new();
    for (key, value) in entries {
        if map.insert(key, value).is_some() {
            return Err(SheetTkoPackageError::DuplicateRecord);
        }
    }
    Ok(map)
}

impl From<&SheetDocument> for SheetContentDtoV1 {
    fn from(document: &SheetDocument) -> Self {
        Self {
            id: document.id.as_str().to_owned(),
            title: document.title.clone(),
            schema_version: document.schema_version.value(),
            revision: document.revision,
            worksheets: document
                .worksheets
                .iter()
                .map(|sheet| WorksheetDto {
                    id: sheet.id.as_str().to_owned(),
                    name: sheet.name.clone(),
                    cells: sheet
                        .cells
                        .iter()
                        .map(|(address, value)| CellDto {
                            address: (*address).into(),
                            value: value.clone().into(),
                        })
                        .collect(),
                })
                .collect(),
            cell_formats: document
                .cell_formats
                .iter()
                .map(|(id, formats)| FormatGroupDto {
                    worksheet_id: id.as_str().to_owned(),
                    formats: formats
                        .iter()
                        .map(|(address, format)| FormatEntryDto {
                            address: (*address).into(),
                            format: (*format).into(),
                        })
                        .collect(),
                })
                .collect(),
            conditional_formats: document
                .conditional_formats
                .values()
                .cloned()
                .map(Into::into)
                .collect(),
            tables: document.tables.values().cloned().map(Into::into).collect(),
            charts: document.charts.values().cloned().map(Into::into).collect(),
        }
    }
}

impl TryFrom<SheetContentDtoV1> for SheetDocument {
    type Error = SheetTkoPackageError;

    fn try_from(value: SheetContentDtoV1) -> Result<Self, Self::Error> {
        let worksheets = value
            .worksheets
            .into_iter()
            .map(|sheet| {
                Ok(Worksheet {
                    id: WorksheetId::new(sheet.id),
                    name: sheet.name,
                    cells: unique_map(
                        sheet
                            .cells
                            .into_iter()
                            .map(|cell| (cell.address.into(), cell.value.into())),
                    )?,
                })
            })
            .collect::<Result<Vec<_>, Self::Error>>()?;
        let groups = value
            .cell_formats
            .into_iter()
            .map(|group| {
                let formats = unique_map(
                    group
                        .formats
                        .into_iter()
                        .map(|entry| (entry.address.into(), entry.format.into())),
                )?;
                Ok((WorksheetId::new(group.worksheet_id), formats))
            })
            .collect::<Result<Vec<_>, Self::Error>>()?;
        Ok(Self {
            id: DocumentId::new(value.id),
            title: value.title,
            schema_version: DocumentSchemaVersion::new(value.schema_version),
            revision: value.revision,
            worksheets,
            cell_formats: unique_map(groups)?,
            conditional_formats: unique_map(value.conditional_formats.into_iter().map(|dto| {
                let rule: SheetConditionalFormatRule = dto.into();
                (rule.id.clone(), rule)
            }))?,
            tables: unique_map(value.tables.into_iter().map(|dto| {
                let table: SheetTable = dto.into();
                (table.id.clone(), table)
            }))?,
            charts: unique_map(value.charts.into_iter().map(|dto| {
                let chart: SheetChart = dto.into();
                (chart.id.clone(), chart)
            }))?,
        })
    }
}

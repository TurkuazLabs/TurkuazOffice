// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-sheet/src/services/sheet_tko_service.rs
// Amac: Sheet TKO v1 byte codec ve strict profile validation
// Modul - Service Rust
// Version: 0.1.0
// Aciklama: Ortak ZIP/YAML Tool, schema, identity ve domain kurallari
// Bagimli Oldugu Katman: Service -> Tool -> Config

use std::collections::BTreeSet;

use turkuaz_office_core::DocumentSchemaVersion;
use turkuaz_office_core::config::constants::{
    MAX_TKO_CONTENT_BYTES, MAX_TKO_MANIFEST_BYTES, TKO_MANIFEST_ENTRY,
};
use turkuaz_office_core::tools::tko_archive_tool::{TkoArchiveError, TkoArchiveTool};
use turkuaz_office_core::tools::tko_yaml_tool::{TkoYamlError, TkoYamlTool};

use crate::config::constants::{
    MAX_CONDITIONAL_FORMAT_RULES, MAX_SHEET_REVISION, MAX_SHEET_TKO_CHARTS, MAX_SHEET_TKO_TABLES,
    MAX_SHEET_TKO_WORKSHEETS, MAX_WORKSHEET_NAME_LENGTH, SHEET_DOCUMENT_KIND,
    SHEET_TKO_FORMAT_VERSION, TKO_SHEET_CONTENT_ENTRY,
};
use crate::repositories::sheet_document_repository::InMemorySheetDocumentRepository;
use crate::services::sheet_service::{SheetError, SheetService};
use crate::services::sheet_tko_types::{SheetContentDtoV1, SheetManifestDtoV1};
use crate::services::sheet_types::SheetDocument;
use crate::tools::sheet_id_tool::SequentialSheetIdTool;

type Domain = SheetService<InMemorySheetDocumentRepository, SequentialSheetIdTool>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetTkoPackageError {
    Archive(TkoArchiveError),
    Yaml(TkoYamlError),
    MissingEntry,
    UnexpectedEntry,
    ManifestTooLarge,
    ContentTooLarge,
    UnsupportedFormatVersion,
    InvalidDocumentKind,
    UnsupportedCapability,
    MigrationRequired,
    FutureSchema,
    ManifestContentMismatch,
    RevisionOutOfRange,
    DuplicateRecord,
    DocumentAlreadyLoaded,
    InvalidIdentity,
    InvalidWorksheet,
    InvalidReference,
    ResourceLimit,
    Domain(SheetError),
}

impl From<TkoArchiveError> for SheetTkoPackageError {
    fn from(error: TkoArchiveError) -> Self {
        Self::Archive(error)
    }
}

impl From<TkoYamlError> for SheetTkoPackageError {
    fn from(error: TkoYamlError) -> Self {
        Self::Yaml(error)
    }
}

impl From<SheetError> for SheetTkoPackageError {
    fn from(error: SheetError) -> Self {
        Self::Domain(error)
    }
}

pub struct SheetTkoPackageService;

impl SheetTkoPackageService {
    pub fn serialize(
        document: &SheetDocument,
        app_version: &str,
    ) -> Result<Vec<u8>, SheetTkoPackageError> {
        Self::validate(document)?;
        let manifest = SheetManifestDtoV1 {
            format_version: SHEET_TKO_FORMAT_VERSION,
            schema_version: document.schema_version.value(),
            document_kind: SHEET_DOCUMENT_KIND.to_owned(),
            document_id: document.id.as_str().to_owned(),
            revision: document.revision,
            created_by_app_version: app_version.to_owned(),
            required_capabilities: Vec::new(),
        };
        let manifest = TkoYamlTool::serialize(&manifest)?;
        let content = TkoYamlTool::serialize(&SheetContentDtoV1::from(document))?;
        Self::validate_sizes(&manifest, &content)?;
        Ok(TkoArchiveTool::encode(&[
            (TKO_MANIFEST_ENTRY, &manifest),
            (TKO_SHEET_CONTENT_ENTRY, &content),
        ])?)
    }

    pub fn deserialize(bytes: &[u8]) -> Result<SheetDocument, SheetTkoPackageError> {
        let mut entries = TkoArchiveTool::decode(bytes)?;
        let manifest = entries
            .remove(TKO_MANIFEST_ENTRY)
            .ok_or(SheetTkoPackageError::MissingEntry)?;
        let content = entries
            .remove(TKO_SHEET_CONTENT_ENTRY)
            .ok_or(SheetTkoPackageError::MissingEntry)?;
        if !entries.is_empty() {
            return Err(SheetTkoPackageError::UnexpectedEntry);
        }
        Self::validate_sizes(&manifest, &content)?;
        let manifest: SheetManifestDtoV1 = TkoYamlTool::deserialize(&manifest)?;
        if manifest.format_version != SHEET_TKO_FORMAT_VERSION {
            return Err(SheetTkoPackageError::UnsupportedFormatVersion);
        }
        if manifest.document_kind != SHEET_DOCUMENT_KIND {
            return Err(SheetTkoPackageError::InvalidDocumentKind);
        }
        if !manifest.required_capabilities.is_empty() {
            return Err(SheetTkoPackageError::UnsupportedCapability);
        }
        Self::validate_schema(DocumentSchemaVersion::new(manifest.schema_version))?;
        let content: SheetContentDtoV1 = TkoYamlTool::deserialize(&content)?;
        let document = SheetDocument::try_from(content)?;
        if manifest.document_id != document.id.as_str()
            || manifest.schema_version != document.schema_version.value()
            || manifest.revision != document.revision
        {
            return Err(SheetTkoPackageError::ManifestContentMismatch);
        }
        Self::validate(&document)?;
        Ok(document)
    }

    fn validate_sizes(manifest: &[u8], content: &[u8]) -> Result<(), SheetTkoPackageError> {
        if manifest.len() as u64 > MAX_TKO_MANIFEST_BYTES {
            return Err(SheetTkoPackageError::ManifestTooLarge);
        }
        if content.len() as u64 > MAX_TKO_CONTENT_BYTES {
            return Err(SheetTkoPackageError::ContentTooLarge);
        }
        Ok(())
    }

    fn validate_schema(schema: DocumentSchemaVersion) -> Result<(), SheetTkoPackageError> {
        if schema > DocumentSchemaVersion::current() {
            return Err(SheetTkoPackageError::FutureSchema);
        }
        if schema < DocumentSchemaVersion::current() {
            return Err(SheetTkoPackageError::MigrationRequired);
        }
        Ok(())
    }

    fn validate(document: &SheetDocument) -> Result<(), SheetTkoPackageError> {
        if document.revision > MAX_SHEET_REVISION {
            return Err(SheetTkoPackageError::RevisionOutOfRange);
        }
        Self::validate_schema(document.schema_version)?;
        if document.id.as_str().trim().is_empty() {
            return Err(SheetTkoPackageError::InvalidIdentity);
        }
        if document.worksheets.is_empty() {
            return Err(SheetTkoPackageError::InvalidWorksheet);
        }
        if document.worksheets.len() > MAX_SHEET_TKO_WORKSHEETS
            || document.tables.len() > MAX_SHEET_TKO_TABLES
            || document.charts.len() > MAX_SHEET_TKO_CHARTS
            || document.conditional_formats.len() > MAX_CONDITIONAL_FORMAT_RULES
        {
            return Err(SheetTkoPackageError::ResourceLimit);
        }
        let mut worksheets = BTreeSet::new();
        for worksheet in &document.worksheets {
            if worksheet.id.as_str().trim().is_empty()
                || worksheet.name.trim().is_empty()
                || worksheet.name.chars().count() > MAX_WORKSHEET_NAME_LENGTH
            {
                return Err(SheetTkoPackageError::InvalidWorksheet);
            }
            if !worksheets.insert(&worksheet.id) {
                return Err(SheetTkoPackageError::DuplicateRecord);
            }
            for (address, value) in &worksheet.cells {
                Domain::validate_address(*address)?;
                Domain::validate_value(value)?;
            }
        }
        for (id, formats) in &document.cell_formats {
            if !worksheets.contains(id) {
                return Err(SheetTkoPackageError::InvalidReference);
            }
            for (address, format) in formats {
                Domain::validate_address(*address)?;
                Domain::validate_format(*format)?;
            }
        }
        let mut tables = Vec::new();
        for (id, table) in &document.tables {
            if id != &table.id || id.as_str().trim().is_empty() {
                return Err(SheetTkoPackageError::InvalidIdentity);
            }
            if !worksheets.contains(&table.worksheet_id) {
                return Err(SheetTkoPackageError::InvalidReference);
            }
            Domain::validate_table_range(table.range)?;
            if tables.iter().any(|other: &&crate::SheetTable| {
                other.worksheet_id == table.worksheet_id
                    && Domain::ranges_overlap(other.range, table.range)
            }) {
                return Err(SheetError::TableRangeOverlap.into());
            }
            tables.push(table);
        }
        for (id, rule) in &document.conditional_formats {
            if id != &rule.id || id.as_str().trim().is_empty() {
                return Err(SheetTkoPackageError::InvalidIdentity);
            }
            if !worksheets.contains(&rule.worksheet_id) {
                return Err(SheetTkoPackageError::InvalidReference);
            }
            Domain::validate_range(rule.range)?;
            Domain::validate_conditional_format_condition(&rule.condition)?;
        }
        for (id, chart) in &document.charts {
            if id != &chart.id || id.as_str().trim().is_empty() {
                return Err(SheetTkoPackageError::InvalidIdentity);
            }
            if !worksheets.contains(&chart.worksheet_id) {
                return Err(SheetTkoPackageError::InvalidReference);
            }
            Domain::validate_chart_definition(
                &chart.title,
                chart.start_row,
                chart.end_row,
                chart.category_column,
                chart.value_column,
            )?;
        }
        Ok(())
    }
}

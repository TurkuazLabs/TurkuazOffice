// Dosya Yolu: REPO_ROOT/apps/desktop/src/language/sheet-error-message.ts
// Amac: Stabil Sheet error code degerlerini typed UI label'a cevirir
// Modul - Language TypeScript
// Version: 0.1.0
// Aciklama: Bilinmeyen hata mesajlarini kullaniciya teknik icerik olarak yansitmaz
// Bagimli Oldugu Katman: Language -> Config

import { ERROR_CODES } from "../config/error-codes";
import type { DesktopLabelKey } from "./labels";
import type { LanguageService } from "./language-service";

type SheetErrorCode = Extract<(typeof ERROR_CODES)[keyof typeof ERROR_CODES], `sheet.${string}`>;

const SHEET_ERROR_LABELS = {
  [ERROR_CODES.sheetDocumentNotFound]: "sheetErrorDocumentNotFound",
  [ERROR_CODES.sheetRevisionConflict]: "sheetErrorRevisionConflict",
  [ERROR_CODES.sheetRevisionExhausted]: "sheetErrorRevisionExhausted",
  [ERROR_CODES.sheetNothingToUndo]: "sheetErrorNothingToUndo",
  [ERROR_CODES.sheetNothingToRedo]: "sheetErrorNothingToRedo",
  [ERROR_CODES.sheetWorksheetNotFound]: "sheetErrorWorksheetNotFound",
  [ERROR_CODES.sheetInvalidCellReference]: "sheetErrorInvalidCellReference",
  [ERROR_CODES.sheetCellTextTooLong]: "sheetErrorCellTextTooLong",
  [ERROR_CODES.sheetCellNumberNotFinite]: "sheetErrorCellNumberNotFinite",
  [ERROR_CODES.sheetInvalidFormula]: "sheetErrorInvalidFormula",
  [ERROR_CODES.sheetFormulaCycle]: "sheetErrorFormulaCycle",
  [ERROR_CODES.sheetFormulaDepthExceeded]: "sheetErrorFormulaDepthExceeded",
  [ERROR_CODES.sheetFormulaDivisionByZero]: "sheetErrorFormulaDivisionByZero",
  [ERROR_CODES.sheetFormulaNonNumericReference]: "sheetErrorFormulaNonNumericReference",
  [ERROR_CODES.sheetFormulaRangeNotAllowed]: "sheetErrorFormulaRangeNotAllowed",
  [ERROR_CODES.sheetFormulaRangeTooLarge]: "sheetErrorFormulaRangeTooLarge",
  [ERROR_CODES.sheetFormulaResultNotFinite]: "sheetErrorFormulaResultNotFinite",
  [ERROR_CODES.sheetInvalidCellFormat]: "sheetErrorInvalidCellFormat",
  [ERROR_CODES.sheetInvalidRange]: "sheetErrorInvalidRange",
  [ERROR_CODES.sheetQueryTooLarge]: "sheetErrorQueryTooLarge",
  [ERROR_CODES.sheetInvalidFilter]: "sheetErrorInvalidFilter",
  [ERROR_CODES.sheetTableNotFound]: "sheetErrorTableNotFound",
  [ERROR_CODES.sheetInvalidTableRange]: "sheetErrorInvalidTableRange",
  [ERROR_CODES.sheetTableRangeOverlap]: "sheetErrorTableRangeOverlap",
  [ERROR_CODES.sheetConditionalFormatNotFound]: "sheetErrorConditionalFormatNotFound",
  [ERROR_CODES.sheetInvalidConditionalFormat]: "sheetErrorInvalidConditionalFormat",
  [ERROR_CODES.sheetConditionalFormatLimit]: "sheetErrorConditionalFormatLimit",
  [ERROR_CODES.sheetChartNotFound]: "sheetErrorChartNotFound",
  [ERROR_CODES.sheetInvalidChartTitle]: "sheetErrorInvalidChartTitle",
  [ERROR_CODES.sheetInvalidChartRange]: "sheetErrorInvalidChartRange",
  [ERROR_CODES.sheetChartTooManyPoints]: "sheetErrorChartTooManyPoints",
  [ERROR_CODES.sheetChartCategoryNotText]: "sheetErrorChartCategoryNotText",
  [ERROR_CODES.sheetChartValueNotNumeric]: "sheetErrorChartValueNotNumeric",
  [ERROR_CODES.sheetFileExtensionInvalid]: "sheetErrorFileExtensionInvalid",
  [ERROR_CODES.sheetFilePathInvalid]: "sheetErrorFilePathInvalid",
  [ERROR_CODES.sheetFileReadFailed]: "sheetErrorFileReadFailed",
  [ERROR_CODES.sheetFileWriteFailed]: "sheetErrorFileWriteFailed",
  [ERROR_CODES.sheetFileLocked]: "sheetErrorFileLocked",
  [ERROR_CODES.sheetExternalChangeConflict]: "sheetErrorExternalChangeConflict",
  [ERROR_CODES.sheetTkoInvalid]: "sheetErrorTkoInvalid",
  [ERROR_CODES.sheetTkoFutureSchema]: "sheetErrorTkoFutureSchema",
  [ERROR_CODES.sheetTkoMigrationRequired]: "sheetErrorTkoMigrationRequired",
  [ERROR_CODES.sheetDocumentAlreadyLoaded]: "sheetErrorDocumentAlreadyLoaded",
  [ERROR_CODES.sheetSaveAsRequired]: "sheetErrorSaveAsRequired",
  [ERROR_CODES.sheetSaveAsSamePath]: "sheetErrorSaveAsSamePath",
  [ERROR_CODES.sheetUnsavedChanges]: "sheetErrorUnsavedChanges",
  [ERROR_CODES.sheetRecoveryInvalid]: "sheetErrorRecoveryInvalid",
  [ERROR_CODES.sheetRecoveryNotFound]: "sheetErrorRecoveryNotFound",
  [ERROR_CODES.sheetRecoveryScanLimit]: "sheetErrorRecoveryScanLimit",
  [ERROR_CODES.sheetRecoveryCleanupRequired]: "sheetErrorRecoveryCleanupRequired",
  [ERROR_CODES.sheetRecoveryAlreadyOwned]: "sheetErrorRecoveryAlreadyOwned",
  [ERROR_CODES.sheetMultipleWorksheetsUnsupported]: "sheetMultipleWorksheetsUnsupported",
  [ERROR_CODES.sheetSaveCleanupWarning]: "sheetSaveCleanupWarning",
  [ERROR_CODES.sheetCloseBusy]: "sheetErrorCloseBusy",
} satisfies Record<SheetErrorCode, DesktopLabelKey>;

export function sheetErrorMessage(language: LanguageService, code: string | null | undefined): string {
  if (code === null || code === undefined || code.length === 0) {
    return "";
  }
  if (code === ERROR_CODES.stateLock) {
    return language.text("sheetErrorStateLock");
  }
  if (Object.prototype.hasOwnProperty.call(SHEET_ERROR_LABELS, code)) {
    return language.text(SHEET_ERROR_LABELS[code as SheetErrorCode]);
  }
  return language.text("sheetError");
}

// Only registered stable codes may appear in diagnostic attributes; never raw unknown payloads.
export function sheetDiagnosticCode(code: string | null | undefined): string | undefined {
  if (code === ERROR_CODES.stateLock || code === ERROR_CODES.unknown) {
    return code;
  }
  return code && Object.prototype.hasOwnProperty.call(SHEET_ERROR_LABELS, code) ? code : undefined;
}

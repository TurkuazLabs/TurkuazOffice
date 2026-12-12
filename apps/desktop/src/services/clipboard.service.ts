// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/services/clipboard.service.ts
// # 📌 Amac: Writer copy/cut/paste representation secimi, sanitizer ve fragment mapping kurallarini yurutur
// # 📌 Modul - FileType: Service - TypeScript
// # Version: 0.2.0
// # Aciklama: Internal Turkuaz MIME > sanitized HTML > plain-text onceligini paragraph-local canonical styled-run mutationina baglar
// Bagimli Oldugu Katman: Service -> Repo -> Tool -> Model

import {
  WRITER_CLIPBOARD_BLOCKED_TAGS,
  WRITER_CLIPBOARD_BLOCK_TAGS,
  WRITER_CLIPBOARD_BOLD_TAGS,
  WRITER_CLIPBOARD_BREAK_TAGS,
  WRITER_CLIPBOARD_FRAGMENT_KIND,
  WRITER_CLIPBOARD_FRAGMENT_SCHEMA_VERSION,
  WRITER_CLIPBOARD_ITALIC_TAGS,
  WRITER_CLIPBOARD_MAX_PAYLOAD_CHARS,
  WRITER_CLIPBOARD_MAX_PARAGRAPHS,
  WRITER_CLIPBOARD_MAX_RUNS,
  WRITER_CLIPBOARD_MAX_TEXT_LENGTH,
  WRITER_CLIPBOARD_UNDERLINE_TAGS,
} from "../config/clipboard";
import {
  MAX_WRITER_FONT_FAMILY_LENGTH,
  MAX_WRITER_FONT_SIZE_HALF_POINTS,
  MIN_WRITER_FONT_SIZE_HALF_POINTS,
} from "../config/typography";
import type {
  ClipboardCharacterStyleModel,
  ClipboardDomNodeModel,
  ClipboardStyledRunModel,
  ClipboardTransferModel,
  ClipboardWriteModel,
  WriterClipboardFragmentModel,
} from "../models/clipboard-model";
import type { WriterSessionRepository } from "../repositories/writer-session.repository";
import type { ClipboardDomTool } from "../tools/clipboard-dom.tool";
import type { ClipboardTool } from "../tools/clipboard.tool";
import type {
  WriterCharacterStyleView,
  WriterClipboardEditGuard,
  WriterParagraphView,
  WriterSelectionView,
  WriterStyledRunInputView,
} from "../views/writer-types";
import type { WriterSessionService } from "./writer-session.service";

export class ClipboardService {
  public constructor(
    private readonly repository: WriterSessionRepository,
    private readonly writerSessionService: WriterSessionService,
    private readonly clipboardTool: ClipboardTool,
    private readonly clipboardDomTool: ClipboardDomTool,
  ) {}

  public pasteCrossParagraphSelection(event: ClipboardEvent): boolean {
    const slices = this.writerSessionService.readCrossParagraphSelection();
    if (slices === null) {
      return false;
    }
    this.clipboardTool.consume(event);
    const first = slices[0];
    const transfer = this.clipboardTool.read(event);
    if (first === undefined || transfer === null || this.repository.fileSession()?.readOnly === true) {
      return true;
    }
    const runs = this.selectPasteRuns(
      transfer,
      this.writerSessionService.insertionStyle(first.paragraphId, first.startOffset),
    );
    if (runs !== null && runs.length > 0) {
      void this.writerSessionService.replaceCrossParagraphSelection(slices, runs);
    }
    return true;
  }

  public cutCrossParagraphSelection(event: ClipboardEvent): boolean {
    const slices = this.writerSessionService.readCrossParagraphSelection();
    if (slices === null) {
      return false;
    }
    this.clipboardTool.consume(event);
    const document = this.repository.document();
    if (document === null || this.repository.fileSession()?.readOnly === true ||
        slices.some((slice) => document.paragraphs.find((item) => item.id === slice.paragraphId)?.plainText !== slice.liveText)) {
      return true;
    }
    if (this.copyCrossParagraphSelection(event, slices)) {
      void this.writerSessionService.deleteCrossParagraphSelection(slices);
    }
    return true;
  }

  public copyCrossParagraphSelection(
    event: ClipboardEvent,
    slices = this.writerSessionService.readCrossParagraphSelection(),
  ): boolean {
    const document = this.repository.document();
    if (slices === null || document === null || slices.length < 2 ||
        slices.length > WRITER_CLIPBOARD_MAX_PARAGRAPHS) {
      return false;
    }
    const firstIndex = document.paragraphs.findIndex((item) => item.id === slices[0]?.paragraphId);
    if (firstIndex < 0) {
      return false;
    }
    const runs: ClipboardStyledRunModel[] = [];
    const plainParts: string[] = [];
    let allCanonical = true;
    let length = slices.length - 1;
    for (const [index, slice] of slices.entries()) {
      const paragraph = document.paragraphs[firstIndex + index];
      const chars = Array.from(slice.liveText);
      if (paragraph?.id !== slice.paragraphId ||
          slice.startOffset < 0 || slice.endOffset < slice.startOffset ||
          slice.endOffset > chars.length) {
        return false;
      }
      const text = chars.slice(slice.startOffset, slice.endOffset).join("");
      length += slice.endOffset - slice.startOffset;
      if (length > WRITER_CLIPBOARD_MAX_TEXT_LENGTH) {
        return false;
      }
      plainParts.push(text);
      if (paragraph.plainText !== slice.liveText) {
        allCanonical = false;
      }
      if (index > 0) {
        this.pushRun(runs, { text: "\n", style: this.toClipboardStyle(
          paragraph.runs[0]?.style ?? this.writerSessionService.insertionStyle(paragraph.id, 0),
        ) });
      }
      for (const run of this.sliceParagraphRuns(paragraph, slice)) {
        this.pushRun(runs, run);
      }
    }
    const plainText = plainParts.join("\n");
    const fragment: WriterClipboardFragmentModel = {
      kind: WRITER_CLIPBOARD_FRAGMENT_KIND,
      schemaVersion: WRITER_CLIPBOARD_FRAGMENT_SCHEMA_VERSION,
      runs,
    };
    const payload = allCanonical && runs.length <= WRITER_CLIPBOARD_MAX_RUNS
      ? this.toWritePayload(fragment)
      : { plainText, html: "", internalFragment: "" };
    if (payload.plainText !== plainText ||
        payload.internalFragment.length > WRITER_CLIPBOARD_MAX_PAYLOAD_CHARS ||
        payload.html.length > WRITER_CLIPBOARD_MAX_PAYLOAD_CHARS) {
      return this.clipboardTool.write(event, { plainText, html: "", internalFragment: "" });
    }
    return this.clipboardTool.write(event, payload);
  }

  public copySelection(
    paragraphId: string,
    editor: HTMLElement,
    event: ClipboardEvent,
  ): void {
    const selection = this.writerSessionService.captureSelection(paragraphId, editor);
    if (selection === null || selection.startOffset === selection.endOffset) {
      return;
    }
    const payload = this.selectionPayload(selection, editor);
    if (payload !== null) {
      this.clipboardTool.write(event, payload);
    }
  }

  public async cutSelection(
    paragraphId: string,
    editor: HTMLElement,
    event: ClipboardEvent,
  ): Promise<void> {
    // Never permit the browser to delete text if the canonical cut fails.
    this.clipboardTool.consume(event);
    if (this.repository.fileSession()?.readOnly === true) {
      return;
    }
    const selection = this.writerSessionService.captureSelection(paragraphId, editor);
    if (selection === null || selection.startOffset === selection.endOffset) {
      return;
    }
    const guard = this.editGuard(paragraphId, editor);
    const payload = this.selectionPayload(selection, editor);
    if (guard === null || payload === null || !this.clipboardTool.write(event, payload)) {
      return;
    }
    this.flushDraftIfNeeded(paragraphId, editor, guard);
    await this.writerSessionService.replaceSelectionWithStyledRuns(
      paragraphId,
      selection.startOffset,
      selection.endOffset,
      [],
      guard,
    );
  }

  public async pasteSelection(
    paragraphId: string,
    editor: HTMLElement,
    event: ClipboardEvent,
  ): Promise<void> {
    this.clipboardTool.consume(event);
    if (this.repository.fileSession()?.readOnly === true) {
      return;
    }
    const selection = this.writerSessionService.captureSelection(paragraphId, editor);
    const transfer = this.clipboardTool.read(event);
    const guard = this.editGuard(paragraphId, editor);
    if (selection === null || transfer === null || guard === null) {
      return;
    }

    const baseStyle = this.writerSessionService.insertionStyle(
      paragraphId,
      selection.startOffset,
    );
    const runs = this.selectPasteRuns(transfer, baseStyle);
    if (runs !== null && runs.length > 0) {
      this.flushDraftIfNeeded(paragraphId, editor, guard);
      await this.writerSessionService.replaceSelectionWithStyledRuns(
        paragraphId,
        selection.startOffset,
        selection.endOffset,
        runs,
        guard,
      );
      return;
    }

    const image = await this.clipboardTool.readImage(event);
    if (image !== null && this.repository.document()?.id === guard.documentId &&
        (editor.textContent ?? "") === guard.paragraphText) {
      this.flushDraftIfNeeded(paragraphId, editor, guard);
      await this.writerSessionService.insertImageData(
        paragraphId,
        image.mediaType,
        image.data,
        "",
        guard,
      );
    }
  }

  private editGuard(paragraphId: string, editor: HTMLElement): WriterClipboardEditGuard | null {
    const document = this.repository.document();
    if (document === null || !document.paragraphs.some((paragraph) => paragraph.id === paragraphId)) {
      return null;
    }
    return { documentId: document.id, paragraphText: editor.textContent ?? "" };
  }

  private flushDraftIfNeeded(
    paragraphId: string,
    editor: HTMLElement,
    guard: WriterClipboardEditGuard,
  ): void {
    const paragraph = this.repository.document()?.paragraphs.find((item) => item.id === paragraphId);
    if (paragraph?.plainText !== guard.paragraphText) {
      // Capture synchronously and enqueue before the guarded clipboard edit.
      void this.writerSessionService.commitParagraphFromEditor(paragraphId, editor);
    }
  }

  private selectionPayload(selection: WriterSelectionView, editor: HTMLElement): ClipboardWriteModel | null {
    const liveText = editor.textContent ?? "";
    const paragraph = this.repository.document()?.paragraphs.find((item) => item.id === selection.paragraphId);
    const chars = Array.from(liveText);
    if (selection.startOffset < 0 || selection.endOffset > chars.length ||
        selection.startOffset >= selection.endOffset) {
      return null;
    }
    if (paragraph?.plainText === liveText) {
      const fragment = this.fragmentFromSelection(selection);
      return fragment === null ? null : this.toWritePayload(fragment);
    }
    // Clipboard events are synchronous. Do not fabricate rich styles from
    // an older canonical snapshot; copy the exact visible selection instead.
    return {
      plainText: chars.slice(selection.startOffset, selection.endOffset).join(""),
      html: "",
      internalFragment: "",
    };
  }

  private fragmentFromSelection(
    selection: WriterSelectionView,
  ): WriterClipboardFragmentModel | null {
    const paragraph = this.repository
      .document()
      ?.paragraphs.find((item) => item.id === selection.paragraphId);
    if (paragraph === undefined) {
      return null;
    }

    const runs = this.sliceParagraphRuns(paragraph, selection);
    if (runs.length === 0) {
      return null;
    }
    return {
      kind: WRITER_CLIPBOARD_FRAGMENT_KIND,
      schemaVersion: WRITER_CLIPBOARD_FRAGMENT_SCHEMA_VERSION,
      runs,
    };
  }

  private sliceParagraphRuns(
    paragraph: WriterParagraphView,
    selection: WriterSelectionView,
  ): readonly ClipboardStyledRunModel[] {
    const output: ClipboardStyledRunModel[] = [];
    let cursor = 0;
    for (const run of paragraph.runs) {
      const codePoints = Array.from(run.text);
      const runStart = cursor;
      const runEnd = cursor + codePoints.length;
      cursor = runEnd;

      const overlapStart = Math.max(selection.startOffset, runStart);
      const overlapEnd = Math.min(selection.endOffset, runEnd);
      if (overlapStart >= overlapEnd) {
        continue;
      }
      const text = codePoints
        .slice(overlapStart - runStart, overlapEnd - runStart)
        .join("");
      this.pushRun(output, {
        text,
        style: this.toClipboardStyle(run.style),
      });
    }
    return output;
  }

  private toWritePayload(fragment: WriterClipboardFragmentModel): ClipboardWriteModel {
    return {
      internalFragment: JSON.stringify(fragment),
      html: fragment.runs.map((run) => run.text.split("\n")
        .map((text) => text === "" ? "" : this.runToHtml({ ...run, text }))
        .join("<br>")).join(""),
      plainText: fragment.runs.map((run) => run.text).join(""),
    };
  }

  private selectPasteRuns(
    transfer: ClipboardTransferModel,
    baseStyle: WriterCharacterStyleView,
  ): readonly WriterStyledRunInputView[] | null {
    const internal = this.parseInternalFragment(transfer.internalFragment);
    if (internal !== null) {
      return internal.map((run) => this.toWriterRun(run));
    }

    const html = this.parseHtmlFragment(transfer.html, baseStyle);
    if (html !== null) {
      return html.map((run) => this.toWriterRun(run));
    }

    const plainText = transfer.plainText.replace(/\u0000/gu, "").replace(/\r\n?/gu, "\n");
    if (plainText.length === 0 || Array.from(plainText).length > WRITER_CLIPBOARD_MAX_TEXT_LENGTH ||
        plainText.split("\n").length > WRITER_CLIPBOARD_MAX_PARAGRAPHS) {
      return null;
    }
    return [{ text: plainText, style: baseStyle }];
  }

  private parseInternalFragment(raw: string): readonly ClipboardStyledRunModel[] | null {
    if (raw.length === 0 || raw.length > WRITER_CLIPBOARD_MAX_PAYLOAD_CHARS) {
      return null;
    }
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch {
      return null;
    }
    if (!this.isRecord(parsed)) {
      return null;
    }
    if (
      parsed.kind !== WRITER_CLIPBOARD_FRAGMENT_KIND ||
      parsed.schemaVersion !== WRITER_CLIPBOARD_FRAGMENT_SCHEMA_VERSION ||
      !Array.isArray(parsed.runs) ||
      parsed.runs.length === 0 ||
      parsed.runs.length > WRITER_CLIPBOARD_MAX_RUNS
    ) {
      return null;
    }

    const runs: ClipboardStyledRunModel[] = [];
    let totalLength = 0;
    let paragraphCount = 1;
    for (const rawRun of parsed.runs) {
      const run = this.parseInternalRun(rawRun);
      if (run === null) {
        return null;
      }
      totalLength += Array.from(run.text).length;
      paragraphCount += run.text.split("\n").length - 1;
      if (totalLength > WRITER_CLIPBOARD_MAX_TEXT_LENGTH ||
          paragraphCount > WRITER_CLIPBOARD_MAX_PARAGRAPHS) {
        return null;
      }
      this.pushRun(runs, run);
    }
    return runs.length === 0 ? null : runs;
  }

  private parseInternalRun(value: unknown): ClipboardStyledRunModel | null {
    if (!this.isRecord(value) || typeof value.text !== "string" || !this.isRecord(value.style)) {
      return null;
    }
    const style = value.style;
    if (
      typeof style.bold !== "boolean" ||
      typeof style.italic !== "boolean" ||
      typeof style.underline !== "boolean" ||
      typeof style.fontFamily !== "string" ||
      style.fontFamily.length === 0 ||
      style.fontFamily.length > MAX_WRITER_FONT_FAMILY_LENGTH ||
      typeof style.fontSizeHalfPoints !== "number" ||
      !Number.isInteger(style.fontSizeHalfPoints) ||
      style.fontSizeHalfPoints < MIN_WRITER_FONT_SIZE_HALF_POINTS ||
      style.fontSizeHalfPoints > MAX_WRITER_FONT_SIZE_HALF_POINTS
    ) {
      return null;
    }
    const text = value.text.replace(/\u0000/gu, "").replace(/\r\n?/gu, "\n");
    if (text.length === 0) {
      return null;
    }
    return {
      text,
      style: {
        bold: style.bold,
        italic: style.italic,
        underline: style.underline,
        fontFamily: style.fontFamily,
        fontSizeHalfPoints: style.fontSizeHalfPoints,
      },
    };
  }

  private parseHtmlFragment(
    html: string,
    baseStyle: WriterCharacterStyleView,
  ): readonly ClipboardStyledRunModel[] | null {
    if (html.length === 0 || html.length > WRITER_CLIPBOARD_MAX_PAYLOAD_CHARS) {
      return null;
    }
    const nodes = this.clipboardDomTool.parse(html);
    if (nodes === null) {
      return null;
    }
    const output = this.htmlSequence(nodes, this.toClipboardStyle(baseStyle));
    const totalLength = output.reduce((total, run) => total + Array.from(run.text).length, 0);
    const paragraphCount = output.reduce((total, run) => total + run.text.split("\n").length - 1, 1);
    if (totalLength === 0 || totalLength > WRITER_CLIPBOARD_MAX_TEXT_LENGTH ||
        output.length > WRITER_CLIPBOARD_MAX_RUNS || paragraphCount > WRITER_CLIPBOARD_MAX_PARAGRAPHS) {
      return null;
    }
    return output;
  }

  private htmlSequence(
    nodes: readonly ClipboardDomNodeModel[],
    inheritedStyle: ClipboardCharacterStyleModel,
  ): ClipboardStyledRunModel[] {
    const output: ClipboardStyledRunModel[] = [];
    let previousBlock = false;
    let hasPrevious = false;
    const visible = nodes.filter((node) => node.kind === "text" ||
      !WRITER_CLIPBOARD_BLOCKED_TAGS.has(node.tagName));
    for (const [index, node] of visible.entries()) {
      const block = node.kind === "element" && WRITER_CLIPBOARD_BLOCK_TAGS.has(node.tagName);
      const next = visible[index + 1];
      const nextBlock = next?.kind === "element" && WRITER_CLIPBOARD_BLOCK_TAGS.has(next.tagName);
      if (node.kind === "text" && /^\s+$/u.test(node.text) &&
          (previousBlock || nextBlock)) {
        // Ignore markup indentation between block siblings, not inline spaces.
        continue;
      }
      let runs: ClipboardStyledRunModel[];
      if (node.kind === "text") {
        const text = this.normalizeInlineText(node.text);
        if (text === "") {
          continue;
        }
        runs = [{ text, style: inheritedStyle }];
      } else {
        const style = this.applyHtmlStyle(node.tagName, node.style, inheritedStyle);
        if (WRITER_CLIPBOARD_BREAK_TAGS.has(node.tagName)) {
          runs = [{ text: "\n", style }];
        } else {
          const children = node.children.filter((child) =>
            child.kind !== "text" || !/^\s*$/u.test(child.text));
          const placeholder = block && children.length === 1 &&
            children[0]?.kind === "element" &&
            WRITER_CLIPBOARD_BREAK_TAGS.has(children[0].tagName);
          runs = placeholder ? [] : this.htmlSequence(node.children, style);
        }
      }
      if (!block && runs.length === 0) {
        continue;
      }
      if (hasPrevious && (previousBlock || block)) {
        this.pushRun(output, { text: "\n", style: inheritedStyle });
      }
      for (const run of runs) {
        this.pushRun(output, run);
      }
      // Empty blocks are meaningful; wrapper blocks do not add trailing breaks.
      previousBlock = block;
      hasPrevious = true;
    }
    return output;
  }

  private applyHtmlStyle(
    tagName: string,
    css: {
      readonly fontFamily: string;
      readonly fontSize: string;
      readonly fontWeight: string;
      readonly fontStyle: string;
      readonly textDecoration: string;
    },
    inherited: ClipboardCharacterStyleModel,
  ): ClipboardCharacterStyleModel {
    const fontFamily = this.sanitizeFontFamily(css.fontFamily);
    const fontSizeHalfPoints = this.parseCssFontSize(css.fontSize);
    const weight = css.fontWeight.trim().toLowerCase();
    const numericWeight = Number.parseInt(weight, 10);
    const fontStyle = css.fontStyle.trim().toLowerCase();
    const decoration = css.textDecoration.trim().toLowerCase();
    return {
      bold: weight === "normal" ? false : Number.isFinite(numericWeight)
        ? numericWeight >= 600
        : inherited.bold || WRITER_CLIPBOARD_BOLD_TAGS.has(tagName) || weight === "bold",
      italic: fontStyle === "normal" ? false
        : inherited.italic || WRITER_CLIPBOARD_ITALIC_TAGS.has(tagName) ||
          ["italic", "oblique"].includes(fontStyle),
      underline: decoration === "none" ? false
        : inherited.underline || WRITER_CLIPBOARD_UNDERLINE_TAGS.has(tagName) ||
          decoration.includes("underline"),
      fontFamily: fontFamily ?? inherited.fontFamily,
      fontSizeHalfPoints: fontSizeHalfPoints ?? inherited.fontSizeHalfPoints,
    };
  }

  private sanitizeFontFamily(value: string): string | null {
    const first = value.split(",")[0]?.trim() ?? "";
    const unquoted = first.replace(/^['"]|['"]$/g, "").trim();
    if (
      unquoted.length === 0 ||
      unquoted.length > MAX_WRITER_FONT_FAMILY_LENGTH ||
      /[\u0000-\u001F\u007F]/u.test(unquoted)
    ) {
      return null;
    }
    return unquoted;
  }

  private parseCssFontSize(value: string): number | null {
    const match = /^([0-9]+(?:\.[0-9]+)?)(pt|px)$/u.exec(value.trim().toLowerCase());
    if (match === null) {
      return null;
    }
    const numeric = Number.parseFloat(match[1] ?? "");
    const unit = match[2];
    if (!Number.isFinite(numeric)) {
      return null;
    }
    const points = unit === "px" ? (numeric * 72) / 96 : numeric;
    const halfPoints = Math.round(points * 2);
    if (
      halfPoints < MIN_WRITER_FONT_SIZE_HALF_POINTS ||
      halfPoints > MAX_WRITER_FONT_SIZE_HALF_POINTS
    ) {
      return null;
    }
    return halfPoints;
  }

  private pushRun(
    output: ClipboardStyledRunModel[],
    run: ClipboardStyledRunModel,
  ): void {
    if (run.text.length === 0) {
      return;
    }
    const previous = output.at(-1);
    if (previous !== undefined && this.sameStyle(previous.style, run.style)) {
      output[output.length - 1] = {
        text: previous.text + run.text,
        style: previous.style,
      };
      return;
    }
    output.push(run);
  }

  private sameStyle(
    left: ClipboardCharacterStyleModel,
    right: ClipboardCharacterStyleModel,
  ): boolean {
    return (
      left.bold === right.bold &&
      left.italic === right.italic &&
      left.underline === right.underline &&
      left.fontFamily === right.fontFamily &&
      left.fontSizeHalfPoints === right.fontSizeHalfPoints
    );
  }

  private toClipboardStyle(style: WriterCharacterStyleView): ClipboardCharacterStyleModel {
    return {
      bold: style.bold,
      italic: style.italic,
      underline: style.underline,
      fontFamily: style.fontFamily,
      fontSizeHalfPoints: style.fontSizeHalfPoints,
    };
  }

  private toWriterRun(run: ClipboardStyledRunModel): WriterStyledRunInputView {
    return {
      text: run.text,
      style: {
        bold: run.style.bold,
        italic: run.style.italic,
        underline: run.style.underline,
        fontFamily: run.style.fontFamily,
        fontSizeHalfPoints: run.style.fontSizeHalfPoints,
      },
    };
  }

  private runToHtml(run: ClipboardStyledRunModel): string {
    const decorations = run.style.underline ? "text-decoration:underline;" : "";
    const weight = run.style.bold ? "font-weight:700;" : "";
    const italic = run.style.italic ? "font-style:italic;" : "";
    const family = this.escapeHtml(this.escapeCssString(run.style.fontFamily));
    const sizePoints = run.style.fontSizeHalfPoints / 2;
    return `<span style="font-family:&quot;${family}&quot;;font-size:${sizePoints}pt;${weight}${italic}${decorations}">${this.escapeHtml(run.text)}</span>`;
  }

  private escapeHtml(value: string): string {
    return value
      .replace(/&/gu, "&amp;")
      .replace(/</gu, "&lt;")
      .replace(/>/gu, "&gt;")
      .replace(/"/gu, "&quot;")
      .replace(/'/gu, "&#39;");
  }

  private escapeCssString(value: string): string {
    return value
      .replace(/\\/gu, "\\\\")
      .replace(/"/gu, "\\\"")
      .replace(/[\r\n\f]/gu, " ");
  }

  private normalizeInlineText(value: string): string {
    return value
      .replace(/\u0000/gu, "")
      .replace(/\r\n?/gu, "\n")
      .replace(/\n+/gu, " ");
  }

  private isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
  }
}

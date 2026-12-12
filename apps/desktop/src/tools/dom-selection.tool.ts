// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/dom-selection.tool.ts
// # 📌 Amac: Contenteditable DOM selection noktalarini Writer paragraph logical offsetlerine map eder
// # 📌 Modul - FileType: Tool - TypeScript
// # Version: 0.2.3
// # Aciklama: Browser Range/Selection ve UTF-16 detaylarini Service katmanindan izole eder; selection restore destegi saglar
// Bagimli Oldugu Katman: Tool

import {
  WRITER_PARAGRAPH_MARKER_VALUE,
  WRITER_PARAGRAPH_SELECTOR,
} from "../config/dom-contract";
import type { WriterClipboardSelectionSlice, WriterSelectionView } from "../views/writer-types";
import type { TextOffsetTool } from "./text-offset.tool";

interface VerticalSelectionColumn {
  readonly parent: HTMLElement;
  readonly width: number;
  readonly relativeX: number;
  readonly anchorNode: Node;
  readonly anchorOffset: number;
  readonly focusNode: Node;
  readonly focusOffset: number;
}

export class DomSelectionTool {
  private verticalSelectionColumn: VerticalSelectionColumn | null = null;

  public constructor(private readonly textOffsetTool: TextOffsetTool) {}

  public readParagraphSelection(
    root: HTMLElement,
    paragraphId: string,
  ): WriterSelectionView | null {
    const selection = window.getSelection();
    if (
      selection === null ||
      selection.rangeCount === 0 ||
      selection.anchorNode === null ||
      selection.focusNode === null ||
      !this.containsPoint(root, selection.anchorNode) ||
      !this.containsPoint(root, selection.focusNode)
    ) {
      return null;
    }

    const text = root.textContent ?? "";
    const anchorUtf16 = this.utf16OffsetFromPoint(root, selection.anchorNode, selection.anchorOffset);
    const focusUtf16 = this.utf16OffsetFromPoint(root, selection.focusNode, selection.focusOffset);
    if (anchorUtf16 === null || focusUtf16 === null) {
      return null;
    }

    const anchor = this.textOffsetTool.utf16ToLogical(text, anchorUtf16);
    const focus = this.textOffsetTool.utf16ToLogical(text, focusUtf16);
    return {
      paragraphId,
      startOffset: Math.min(anchor, focus),
      endOffset: Math.max(anchor, focus),
      ...(anchor > focus ? { direction: "backward" as const } : {}),
    };
  }

  public selectDocumentText(paragraphIds: readonly string[]): boolean {
    this.verticalSelectionColumn = null;
    const active = this.activeWriterParagraph();
    const parent = active?.parentElement;
    if (active === null || parent == null || paragraphIds.length === 0) {
      return false;
    }
    const editors = Array.from(parent.querySelectorAll<HTMLElement>(WRITER_PARAGRAPH_SELECTOR))
      .filter((editor) => editor.parentElement === parent);
    // Never select surrounding UI or a partially rendered document.
    if (editors.length !== paragraphIds.length ||
        editors.some((editor, index) => editor.dataset.writerParagraphId !== paragraphIds[index])) {
      return false;
    }
    const first = editors[0]!;
    const last = editors[editors.length - 1]!;
    const start = this.domPointFromLogicalOffset(first, 0);
    const end = this.domPointFromLogicalOffset(last, this.textOffsetTool.logicalLength(this.plainText(last)));
    const selection = window.getSelection();
    if (selection === null || start === null || end === null) {
      return false;
    }
    const range = document.createRange();
    range.setStart(start.node, start.utf16Offset);
    range.setEnd(end.node, end.utf16Offset);
    selection.removeAllRanges();
    selection.addRange(range);
    return true;
  }

  public extendHorizontalSelection(
    paragraphIds: readonly string[],
    direction: "left" | "right",
    byWord = false,
  ): boolean {
    this.verticalSelectionColumn = null;
    return this.extendKeyboardSelection(paragraphIds, direction, byWord);
  }

  public extendVerticalSelection(
    paragraphIds: readonly string[],
    direction: "up" | "down",
  ): boolean {
    return this.extendKeyboardSelection(paragraphIds, direction);
  }

  private extendKeyboardSelection(
    paragraphIds: readonly string[],
    direction: "left" | "right" | "up" | "down",
    byWord = false,
  ): boolean {
    const active = this.activeWriterParagraph();
    const selection = window.getSelection();
    const parent = active?.parentElement;
    if (active === null || parent == null || selection === null || selection.rangeCount !== 1 ||
        selection.anchorNode === null || selection.focusNode === null ||
        typeof selection.setBaseAndExtent !== "function") {
      return false;
    }
    const editors = Array.from(parent.querySelectorAll<HTMLElement>(WRITER_PARAGRAPH_SELECTOR))
      .filter((editor) => editor.parentElement === parent);
    if (editors.length !== paragraphIds.length ||
        editors.some((editor, index) => editor.dataset.writerParagraphId !== paragraphIds[index])) {
      return false;
    }
    const anchorNode = selection.anchorNode;
    const anchorOffset = selection.anchorOffset;
    const focusNode = selection.focusNode;
    const anchorIndex = editors.findIndex((editor) => this.containsPoint(editor, anchorNode));
    const focusIndex = editors.findIndex((editor) => this.containsPoint(editor, focusNode));
    if (anchorIndex < 0 || focusIndex < 0 ||
        (active !== editors[anchorIndex] && active !== editors[focusIndex])) {
      return false;
    }
    const focus = editors[focusIndex]!;
    const text = this.plainText(focus);
    const utf16 = this.utf16OffsetFromPoint(focus, focusNode, selection.focusOffset);
    if (utf16 === null) {
      return false;
    }
    const offset = this.textOffsetTool.utf16ToLogical(text, utf16);
    if (direction === "up" || direction === "down") {
      const forward = direction === "down";
      const neighbor = editors[focusIndex + (forward ? 1 : -1)];
      const cross = anchorIndex !== focusIndex;
      const caret = document.createRange();
      caret.setStart(focusNode, selection.focusOffset);
      caret.collapse(true);
      if (typeof caret.getBoundingClientRect !== "function") {
        return cross;
      }
      const rect = caret.getBoundingClientRect();
      const bounds = focus.getBoundingClientRect();
      if (rect.height <= 0 || bounds.height <= 0) {
        return cross;
      }
      const lineHeight = this.visualLineHeight(focus, rect.height);
      const tolerance = Math.max(lineHeight * 0.6, 6);
      const boundary = forward ? rect.bottom >= bounds.bottom - tolerance
        : rect.top <= bounds.top + tolerance;
      if (!boundary && !cross) {
        this.verticalSelectionColumn = null;
        return false;
      }
      // Keep the desired column relative to the page, not the short line
      // where the previous key press happened to land. DOM identity and
      // endpoint checks prevent reusing it after an unrelated selection.
      const pageRect = parent.getBoundingClientRect();
      const previous = this.verticalSelectionColumn;
      const relativeX = previous !== null && previous.parent === parent &&
        previous.width === pageRect.width &&
        previous.anchorNode === anchorNode && previous.anchorOffset === anchorOffset &&
        previous.focusNode === focusNode && previous.focusOffset === selection.focusOffset
        ? previous.relativeX : rect.left - pageRect.left;
      const preferredX = pageRect.left + relativeX;
      let target = focus;
      let projected: number | null;
      if (boundary) {
        if (neighbor === undefined ||
            (forward ? focus.nextElementSibling : focus.previousElementSibling) !== neighbor) {
          return cross || neighbor !== undefined;
        }
        target = neighbor;
        projected = this.projectBoundaryOffset(target, rect, direction, preferredX);
      } else {
        const point = this.caretPointFromViewport(this.clampViewportX(preferredX, bounds),
          (rect.top + rect.bottom) / 2 + (forward ? lineHeight : -lineHeight));
        projected = point !== null && this.containsPoint(target, point.node)
          ? this.logicalOffsetFromPoint(target, point.node, point.offset) : null;
        if (projected === offset) {
          return true;
        }
      }
      if (projected === null && boundary && this.plainText(target) === "") {
        projected = 0;
      }
      if (projected === null) {
        return cross;
      }
      const point = this.domPointFromLogicalOffset(target, projected);
      if (point !== null) {
        selection.setBaseAndExtent(anchorNode, anchorOffset, point.node, point.utf16Offset);
        this.verticalSelectionColumn = {
          parent, width: pageRect.width, relativeX,
          anchorNode, anchorOffset, focusNode: point.node, focusOffset: point.utf16Offset,
        };
        target.scrollIntoView?.({ block: "nearest" });
      }
      return true;
    }
    const forward = direction === "right";
    const length = this.textOffsetTool.logicalLength(text);
    let target = focus;
    let targetOffset: number;
    if (forward ? offset === length : offset === 0) {
      const neighbor = editors[focusIndex + (forward ? 1 : -1)];
      if (neighbor === undefined) {
        // A cross-paragraph selection must not escape to surrounding UI.
        return anchorIndex !== focusIndex;
      }
      if ((forward ? focus.nextElementSibling : focus.previousElementSibling) !== neighbor) {
        // Do not step across embedded non-text blocks.
        return true;
      }
      target = neighbor;
      targetOffset = forward ? 0 : this.textOffsetTool.logicalLength(this.plainText(neighbor));
    } else {
      // Keep native movement inside a single editing host. Only an already
      // cross-paragraph range needs explicit intra-paragraph grapheme steps.
      if (anchorIndex === focusIndex) {
        return false;
      }
      if (byWord) {
        const wordOffset = this.textOffsetTool.wordSelectionOffset(text, offset, direction);
        if (wordOffset === null) {
          return true;
        }
        targetOffset = wordOffset;
      } else {
        const grapheme = this.textOffsetTool.graphemeDeletionRange(text, offset, forward ? "delete" : "backspace");
        if (grapheme === null) {
          return true;
        }
        targetOffset = forward ? grapheme.end : grapheme.start;
      }
    }
    const point = this.domPointFromLogicalOffset(target, targetOffset);
    if (point === null) {
      return true;
    }
    selection.setBaseAndExtent(anchorNode, anchorOffset, point.node, point.utf16Offset);
    return true;
  }

  public readCrossParagraphSelection(): readonly WriterClipboardSelectionSlice[] | null {
    const selection = window.getSelection();
    if (selection === null || selection.rangeCount !== 1 || selection.isCollapsed) {
      return null;
    }
    const range = selection.getRangeAt(0);
    const editors = Array.from(document.querySelectorAll<HTMLElement>(WRITER_PARAGRAPH_SELECTOR));
    const startIndex = editors.findIndex((editor) => this.containsPoint(editor, range.startContainer));
    const endIndex = editors.findIndex((editor) => this.containsPoint(editor, range.endContainer));
    if (startIndex < 0 || endIndex <= startIndex) {
      return null;
    }
    const first = editors[startIndex]!;
    const last = editors[endIndex]!;
    if (first.parentElement === null || first.parentElement !== last.parentElement) {
      return null;
    }
    const start = this.utf16OffsetFromPoint(first, range.startContainer, range.startOffset);
    const end = this.utf16OffsetFromPoint(last, range.endContainer, range.endOffset);
    if (start === null || end === null) {
      return null;
    }
    const slices: WriterClipboardSelectionSlice[] = [];
    for (let index = startIndex; index <= endIndex; index += 1) {
      const editor = editors[index]!;
      const paragraphId = editor.dataset.writerParagraphId;
      if (paragraphId === undefined || editor.parentElement !== first.parentElement) {
        return null;
      }
      const liveText = this.plainText(editor);
      slices.push({
        paragraphId,
        liveText,
        startOffset: index === startIndex ? this.textOffsetTool.utf16ToLogical(liveText, start) : 0,
        endOffset: index === endIndex
          ? this.textOffsetTool.utf16ToLogical(liveText, end)
          : this.textOffsetTool.logicalLength(liveText),
      });
    }
    return slices;
  }

  public restoreParagraphSelection(
    root: HTMLElement,
    selectionView: WriterSelectionView,
  ): boolean {
    this.verticalSelectionColumn = null;
    if (
      selectionView.paragraphId !== root.dataset.writerParagraphId ||
      !Number.isInteger(selectionView.startOffset) ||
      !Number.isInteger(selectionView.endOffset) ||
      selectionView.startOffset > selectionView.endOffset
    ) {
      return false;
    }

    const start = this.domPointFromLogicalOffset(root, selectionView.startOffset);
    const end = this.domPointFromLogicalOffset(root, selectionView.endOffset);
    if (start === null || end === null) {
      return false;
    }

    const range = document.createRange();
    range.setStart(start.node, start.utf16Offset);
    range.setEnd(end.node, end.utf16Offset);
    const selection = window.getSelection();
    if (selection === null) {
      return false;
    }
    selection.removeAllRanges();
    if (selectionView.direction === "backward" && typeof selection.setBaseAndExtent === "function") {
      selection.setBaseAndExtent(end.node, end.utf16Offset, start.node, start.utf16Offset);
    } else {
      selection.addRange(range);
    }
    return true;
  }

  public plainText(root: HTMLElement): string {
    return root.textContent ?? "";
  }

  public isCaretAtVisualBoundary(
    root: HTMLElement,
    direction: "up" | "down",
  ): boolean {
    const selection = window.getSelection();
    if (
      selection === null ||
      selection.rangeCount === 0 ||
      !selection.isCollapsed ||
      selection.anchorNode === null ||
      !this.containsPoint(root, selection.anchorNode)
    ) {
      return false;
    }

    const range = selection.getRangeAt(0).cloneRange();
    const rootRect = root.getBoundingClientRect();
    const caretRect = range.getBoundingClientRect();
    const computedLineHeight = Number.parseFloat(window.getComputedStyle(root).lineHeight);
    const lineHeight =
      Number.isFinite(computedLineHeight) && computedLineHeight > 0
        ? computedLineHeight
        : Math.max(caretRect.height, 16);

    if (rootRect.height <= 0 || caretRect.height <= 0) {
      return true;
    }

    const tolerance = Math.max(lineHeight * 0.6, 6);
    return direction === "up"
      ? caretRect.top <= rootRect.top + tolerance
      : caretRect.bottom >= rootRect.bottom - tolerance;
  }

  public activeWriterParagraph(): HTMLElement | null {
    const active = document.activeElement;
    if (
      active instanceof HTMLElement &&
      active.dataset.writerParagraph === WRITER_PARAGRAPH_MARKER_VALUE &&
      typeof active.dataset.writerParagraphId === "string"
    ) {
      return active;
    }
    return null;
  }

  public canRestoreHistoryFocus(paragraphId: string): boolean {
    const active = document.activeElement;
    return active === document.body || active === document.documentElement ||
      this.activeWriterParagraph()?.dataset.writerParagraphId === paragraphId;
  }

  public focusAndRestoreParagraphSelection(
    selectionView: WriterSelectionView,
    scrollIntoView = false,
  ): boolean {
    const candidates = document.querySelectorAll<HTMLElement>(WRITER_PARAGRAPH_SELECTOR);
    const editor = Array.from(candidates).find(
      (candidate) => candidate.dataset.writerParagraphId === selectionView.paragraphId,
    );
    if (editor === undefined) {
      return false;
    }
    editor.focus({ preventScroll: true });
    const restored = this.restoreParagraphSelection(editor, selectionView);
    if (restored && scrollIntoView) {
      editor.scrollIntoView?.({ block: "nearest" });
    }
    return restored;
  }

  public adjacentParagraphSelection(
    sourceRoot: HTMLElement,
    targetParagraphId: string,
    direction: "up" | "down",
  ): WriterSelectionView | null {
    const selection = window.getSelection();
    if (
      selection === null ||
      selection.rangeCount === 0 ||
      !selection.isCollapsed ||
      selection.anchorNode === null ||
      !this.containsPoint(sourceRoot, selection.anchorNode)
    ) {
      return null;
    }

    const targetRoot = this.writerParagraphById(targetParagraphId);
    if (targetRoot === null) {
      return null;
    }

    const sourceCaretRect = selection.getRangeAt(0).getBoundingClientRect();
    const logicalOffset = this.projectBoundaryOffset(targetRoot, sourceCaretRect, direction);
    return logicalOffset === null ? null : {
      paragraphId: targetParagraphId,
      startOffset: logicalOffset,
      endOffset: logicalOffset,
    };
  }

  private visualLineHeight(root: HTMLElement, caretHeight: number): number {
    const computed = Number.parseFloat(window.getComputedStyle(root).lineHeight);
    return Number.isFinite(computed) && computed > 0 ? computed : Math.max(caretHeight, 16);
  }

  private clampViewportX(x: number, bounds: DOMRect): number {
    return Math.min(Math.max(x, bounds.left + 1), Math.max(bounds.left + 1, bounds.right - 1));
  }

  private projectBoundaryOffset(
    targetRoot: HTMLElement,
    sourceCaretRect: DOMRect,
    direction: "up" | "down",
    preferredX = sourceCaretRect.left,
  ): number | null {
    const targetRect = targetRoot.getBoundingClientRect();
    const lineHeight = this.visualLineHeight(targetRoot, sourceCaretRect.height);
    const targetX = this.clampViewportX(preferredX, targetRect);
    const halfLine = Math.max(lineHeight / 2, 1);
    const targetY =
      direction === "down"
        ? Math.min(targetRect.bottom - 1, targetRect.top + halfLine)
        : Math.max(targetRect.top + 1, targetRect.bottom - halfLine);

    const point = this.caretPointFromViewport(targetX, targetY);
    if (point === null || !this.containsPoint(targetRoot, point.node)) {
      return null;
    }

    return this.logicalOffsetFromPoint(targetRoot, point.node, point.offset);
  }

  private logicalOffsetFromPoint(root: HTMLElement, node: Node, offset: number): number | null {
    const utf16 = this.utf16OffsetFromPoint(root, node, offset);
    if (utf16 === null) {
      return null;
    }
    const text = this.plainText(root);
    const logical = this.textOffsetTool.utf16ToLogical(text, utf16);
    const cluster = this.textOffsetTool.graphemeDeletionRange(text, logical, "delete");
    if (cluster !== null && logical > cluster.start && logical < cluster.end) {
      return logical - cluster.start <= cluster.end - logical ? cluster.start : cluster.end;
    }
    return logical;
  }

  private containsPoint(root: HTMLElement, node: Node): boolean {
    return node === root || root.contains(node);
  }

  private writerParagraphById(paragraphId: string): HTMLElement | null {
    const candidates = document.querySelectorAll<HTMLElement>(WRITER_PARAGRAPH_SELECTOR);
    return (
      Array.from(candidates).find(
        (candidate) => candidate.dataset.writerParagraphId === paragraphId,
      ) ?? null
    );
  }

  private caretPointFromViewport(
    x: number,
    y: number,
  ): { readonly node: Node; readonly offset: number } | null {
    const browserDocument = document as Document & {
      caretPositionFromPoint?: (
        x: number,
        y: number,
      ) => { readonly offsetNode: Node; readonly offset: number } | null;
      caretRangeFromPoint?: (x: number, y: number) => Range | null;
    };

    const caretPosition = browserDocument.caretPositionFromPoint?.(x, y);
    if (caretPosition !== null && caretPosition !== undefined) {
      return {
        node: caretPosition.offsetNode,
        offset: caretPosition.offset,
      };
    }

    const caretRange = browserDocument.caretRangeFromPoint?.(x, y);
    if (caretRange === null || caretRange === undefined) {
      return null;
    }
    return {
      node: caretRange.startContainer,
      offset: caretRange.startOffset,
    };
  }

  private utf16OffsetFromPoint(root: HTMLElement, node: Node, offset: number): number | null {
    try {
      const range = document.createRange();
      range.selectNodeContents(root);
      range.setEnd(node, offset);
      return range.toString().length;
    } catch {
      return null;
    }
  }

  private domPointFromLogicalOffset(
    root: HTMLElement,
    logicalOffset: number,
  ): { readonly node: Node; readonly utf16Offset: number } | null {
    const totalText = root.textContent ?? "";
    const totalLogical = this.textOffsetTool.logicalLength(totalText);
    if (logicalOffset < 0 || logicalOffset > totalLogical) {
      return null;
    }

    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    let remaining = logicalOffset;
    let current = walker.nextNode();
    while (current !== null) {
      const text = current.textContent ?? "";
      const length = this.textOffsetTool.logicalLength(text);
      if (remaining <= length) {
        return {
          node: current,
          utf16Offset: this.textOffsetTool.logicalToUtf16(text, remaining),
        };
      }
      remaining -= length;
      current = walker.nextNode();
    }

    if (logicalOffset === 0 || logicalOffset === totalLogical) {
      return { node: root, utf16Offset: root.childNodes.length };
    }
    return null;
  }
}

// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/tools/text-offset.tool.ts
// # 📌 Amac: Browser UTF-16 offsetleri ile Writer logical Unicode scalar offsetleri arasinda ceviri yapar
// # 📌 Modul - FileType: Tool - TypeScript
// # Version: 0.2.0
// # Aciklama: Selection, IME ve rich-text edit akisini browser string indeks semantiginden ayirir
// Bagimli Oldugu Katman: Tool

export class TextOffsetTool {
  public utf16ToLogical(text: string, utf16Offset: number): number {
    return Array.from(text.slice(0, utf16Offset)).length;
  }

  public logicalToUtf16(text: string, logicalOffset: number): number {
    return Array.from(text).slice(0, logicalOffset).join("").length;
  }

  public logicalLength(text: string): number {
    return Array.from(text).length;
  }

  public graphemeDeletionRange(
    text: string,
    offset: number,
    direction: "backspace" | "delete",
  ): { start: number; end: number } | null {
    const length = this.logicalLength(text);
    if (!Number.isInteger(offset) || offset < 0 || offset > length) {
      return null;
    }
    let start = 0;
    for (const { segment } of new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(text)) {
      const end = start + this.logicalLength(segment);
      if (direction === "backspace" ? start < offset && offset <= end : start <= offset && offset < end) {
        return { start, end };
      }
      start = end;
    }
    return null;
  }

  public wordSelectionOffset(
    text: string,
    offset: number,
    direction: "left" | "right",
  ): number | null {
    const length = this.logicalLength(text);
    if (!Number.isInteger(offset) || offset < 0 || offset > length) {
      return null;
    }
    // Unicode word segmentation handles Turkish letters and combining marks.
    // In an existing cross-paragraph selection, move to word starts, falling
    // back to the paragraph edge when no further word exists.
    let previous = 0;
    let start = 0;
    for (const { segment, isWordLike } of new Intl.Segmenter(undefined, { granularity: "word" }).segment(text)) {
      if (isWordLike) {
        if (direction === "right" && start > offset) {
          return start;
        }
        if (direction === "left" && start >= offset) {
          return previous;
        }
        previous = start;
      }
      start += this.logicalLength(segment);
    }
    return direction === "right" ? length : previous;
  }

  public removeLogicalRange(text: string, startOffset: number, endOffset: number): string {
    const chars = Array.from(text);
    const start = Math.min(startOffset, endOffset);
    const end = Math.max(startOffset, endOffset);
    return chars.slice(0, start).concat(chars.slice(end)).join("");
  }
}

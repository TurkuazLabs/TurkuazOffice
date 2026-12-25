// @vitest-environment node
// Dosya Yolu: REPO_ROOT/apps/desktop/src/config/ui-tokens.test.mjs
// Amac: DevStandards v3.6.1 tema palette adayinin CSS rolleri ve kontrastini dogrula
// Modul - FileType: Test - JavaScript
// Version: 0.1.0
// Aciklama: Pin 2afad1d1d34ce7cd88443aeee9f608d53dad33c0
// Bagimli Oldugu Katman: Config

import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
const desktop = readFileSync("src/config/ui-tokens.css", "utf8");

const palettes = {
  "light": {
    "background": "#F5F5F7",
    "surface": "#FFFFFF",
    "surface-muted": "#ECECEF",
    "text": "#1D1D1F",
    "text-muted": "#5B5B60",
    "primary": "#005DB8",
    "on-primary": "#FFFFFF",
    "accent": "#0A84FF",
    "border": "#787880",
    "focus": "#0055A5",
    "success": "#166534",
    "warning": "#92400E",
    "error": "#B91C1C",
    "info": "#1D4ED8"
  },
  "dark": {
    "background": "#202020",
    "surface": "#2B2B2B",
    "surface-muted": "#383838",
    "text": "#F5F5F5",
    "text-muted": "#C8C8C8",
    "primary": "#8EC5FF",
    "on-primary": "#101B2A",
    "accent": "#60CDFF",
    "border": "#8C8C8C",
    "focus": "#9BCBFF",
    "success": "#86EFAC",
    "warning": "#FDE68A",
    "error": "#FCA5A5",
    "info": "#93C5FD"
  },
  "turkuaz": {
    "background": "#E9FBF9",
    "surface": "#FFFFFF",
    "surface-muted": "#CCFBF1",
    "text": "#115E59",
    "text-muted": "#475569",
    "primary": "#0F766E",
    "on-primary": "#FFFFFF",
    "accent": "#0D9488",
    "border": "#0F766E",
    "focus": "#115E59",
    "success": "#166534",
    "warning": "#92400E",
    "error": "#B91C1C",
    "info": "#1D4ED8"
  }
};

function luminance(hex) {
  const linear = (offset) => {
    const v = Number.parseInt(hex.slice(offset, offset + 2), 16) / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * linear(1) + 0.7152 * linear(3) + 0.0722 * linear(5);
}
function contrast(a, b) {
  const x = luminance(a), y = luminance(b);
  return (Math.max(x,y) + 0.05) / (Math.min(x,y) + 0.05);
}

describe("DevStandards v3.6.1 theme palettes", () => {
  for (const name of ["light", "dark", "turkuaz"]) {
    const expected = palettes[name];
    it(`${name} matches the approved exact role values`, () => {
      const marker = `:root[data-office-theme="${name}"] {`;
      const block = desktop.slice(desktop.indexOf(marker) + marker.length).split("}")[0] ?? "";
      expect(Object.fromEntries([...block.matchAll(/--to-theme-([\w-]+): (#[\da-fA-F]{6});/g)].map(m => [m[1],m[2]]))).toEqual(expected);
    });
    it(`${name} maintains readable text and interactive contrast`, () => {
      for (const surface of [expected.background, expected.surface, expected["surface-muted"]]) {
        for (const text of [expected.text, expected["text-muted"], expected.primary, expected.success, expected.warning, expected.error, expected.info]) {
          expect(contrast(text, surface)).toBeGreaterThanOrEqual(4.5);
        }
        for (const border of [expected.border, expected.focus]) {
          expect(contrast(border,surface)).toBeGreaterThanOrEqual(3);
        }
      }
      expect(contrast(expected["on-primary"],expected.primary)).toBeGreaterThanOrEqual(4.5);
    });
  }
});

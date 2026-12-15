// Dosya Yolu: REPO_ROOT/apps/desktop/src/config/pdf-viewer.ts
// Amac: PDF onizleme ayarlarini tanimlar
// Modul - FileType: Config - TypeScript
// Version: 0.1.0
// Aciklama: Bounded preview zoom and binary PNG contract
// Bagimli Oldugu Katman: Config

export const PDF_VIEWER = {
  initialZoom: 1,
  minZoom: 0.25,
  maxZoom: 4,
  zoomStep: 0.25,
  initialAntialias: true,
  mimeType: "image/png",
  maxPngBytes: 64 * 1024 * 1024,
} as const;

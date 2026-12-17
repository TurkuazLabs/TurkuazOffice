// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src/config/runtime-config.ts
// # 📌 Amac: Desktop frontend runtime ve development sabitlerini merkezi tutar
// # 📌 Modul - FileType: Config - TypeScript
// # Version: 0.2.4
// # Aciklama: Vite portu, host, debounce ve autosave araligi gibi degerleri magic string olmadan saglar
// Bagimli Oldugu Katman: Config

import packageMetadata from "../../package.json";

export const DESKTOP_APP_VERSION = packageMetadata.version;
export const DESKTOP_DEV_HOST = "127.0.0.1";
export const DESKTOP_DEV_PORT = 1420;
export const WRITER_INPUT_DEBOUNCE_MS = 180;
export const WRITER_TYPING_HISTORY_IDLE_MS = 900;
export const WRITER_AUTOSAVE_INTERVAL_MS = 5_000;
export const SHEET_AUTOSAVE_INTERVAL_MS = 30_000;
export const WRITER_EXTERNAL_CHANGE_POLL_MS = 2_000;

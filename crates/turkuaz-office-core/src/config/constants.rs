// # 📄 Dosya Yolu: REPO_ROOT/crates/turkuaz-office-core/src/config/constants.rs
// # 📌 Amac: Magic string kullanmadan cekirdek varsayilanlarini ve native belge kontratini merkezi olarak tutar
// # 📌 Modul - FileType: Core - Rust
// # Version: 0.2.0
// # Aciklama: Belge, schema ve Web/WASM core ABI sabitlerini merkezi tanimlar
// Bagimli Oldugu Katman: Config

pub const DEFAULT_DOCUMENT_TITLE: &str = "Adsiz Belge";
pub const EMPTY_TEXT: &str = "";
pub const NATIVE_DOCUMENT_EXTENSION: &str = "tko";
pub const CURRENT_DOCUMENT_SCHEMA_VERSION: u32 = 1;
pub const WEB_CORE_ABI_VERSION: u32 = 1;
pub const WEB_CORE_BRIDGE_KIND: &str = "rust-wasm";

// Shared TKO container and content bounds; profile-specific limits stay in modules.
pub const TKO_MANIFEST_ENTRY: &str = "manifest.yml";
pub const MAX_TKO_ARCHIVE_ENTRIES: usize = 20;
pub const MAX_TKO_MANIFEST_BYTES: u64 = 64 * 1024;
pub const MAX_TKO_CONTENT_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_TKO_PACKAGE_BYTES: u64 = 16 * 1024 * 1024;

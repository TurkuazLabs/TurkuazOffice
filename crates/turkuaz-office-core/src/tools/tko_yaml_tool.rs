// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-core/src/tools/tko_yaml_tool.rs
// Amac: Writer ve Sheet icin ortak TKO YAML DTO Tool
// Modul - Tool Rust
// Version: 0.2.0
// Aciklama: Mevcut TKO davranisi ve hata kontrati korunur
// Bagimli Oldugu Katman: Tool -> Config

use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TkoYamlError {
    SerializeFailed,
    DeserializeFailed,
}

pub struct TkoYamlTool;

impl TkoYamlTool {
    pub fn serialize<T: Serialize>(value: &T) -> Result<Vec<u8>, TkoYamlError> {
        noyalib::compat::serde_yaml::to_string(value)
            .map(String::into_bytes)
            .map_err(|_| TkoYamlError::SerializeFailed)
    }

    pub fn deserialize<T: DeserializeOwned + 'static>(bytes: &[u8]) -> Result<T, TkoYamlError> {
        let text = std::str::from_utf8(bytes).map_err(|_| TkoYamlError::DeserializeFailed)?;
        noyalib::compat::serde_yaml::from_str(text).map_err(|_| TkoYamlError::DeserializeFailed)
    }
}

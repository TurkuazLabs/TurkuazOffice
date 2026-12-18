// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/src/controllers/desktop_launch_controller.rs
// # 📌 Amac: Native suite baslatma hedefini frontend composition rootuna IPC ile sunar
// # 📌 Modul - FileType: Controller - Rust
// Version: 0.5.0
// Aciklama: Composition root tarafindan bir kez belirlenen launch hedefini sunar
// Bagimli Oldugu Katman: Controller -> Tool

use tauri::State;

use crate::tools::desktop_launch_tool::DesktopLaunchModule;

#[tauri::command]
#[must_use]
pub fn desktop_get_launch_module(state: State<'_, DesktopLaunchModule>) -> &'static str {
    state.as_str()
}

use tauri::{AppHandle, Emitter, Manager};

use crate::shell;
use crate::state::DeskState;
use crate::store;

pub fn launch_by_id(app: &AppHandle, id: &str, as_admin: bool, confirmed: bool) -> Result<shell::LaunchResult, String> {
    let state = app.state::<DeskState>();
    let _gate = state.gate.lock().unwrap();
    let launched = {
        let mut guard = state.data.lock().unwrap();
        let data = guard.as_mut().ok_or("数据尚未加载")?;
        let item = store::find_item(data, id).cloned().ok_or("找不到项目")?;
        let result = shell::launch(&item, as_admin || item.run_as_admin, confirmed);
        if result.status == "ok" {
            store::mark_launched(data, id);
            let hotkey = state.settings_or_default().invoke.toggle_panel_hotkey.clone();
            let _ = store::save_data(&state.paths, data, &hotkey);
        }
        (item, result)
    };
    let (item, result) = launched;
    if result.status == "ok" {
        let _ = app.emit("data:changed", ());
        let hide = state.settings_or_default().general.hide_panel_after_launch;
        if hide && item.kind != "folder_mirror" {
            crate::winctl::hide_panel(app);
        }
    }
    Ok(result)
}

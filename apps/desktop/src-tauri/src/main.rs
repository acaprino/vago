#![cfg_attr(windows, windows_subsystem = "windows")]
//! The Vago desktop window: Imago's native shell paired with the `vago` command line beside it.

mod cli;
mod error;

use cli::{Cli, StartupInfo};
use error::{CmdError, CmdResult};
use imago_shell::{DARK_GROUND, LIGHT_GROUND, Material, Options, on_run_event, open_main, plugin};
use serde_json::Value;
use tauri::State;

struct AppState {
    cli: Cli,
}

#[tauri::command]
async fn startup(state: State<'_, AppState>) -> CmdResult<StartupInfo> {
    let cli = state.cli.clone();
    tauri::async_runtime::spawn_blocking(move || cli.startup())
        .await
        .map_err(|error| CmdError::failed(format!("startup probe cancelled: {error}"), None))?
}

#[tauri::command]
async fn list_installations(
    state: State<'_, AppState>,
    harness: Option<String>,
    check_updates: Option<bool>,
) -> CmdResult<Value> {
    let cli = state.cli.clone();
    let updates = check_updates.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        cli.list_installations(harness.as_deref(), updates)
    })
    .await
    .map_err(|error| CmdError::failed(format!("list command cancelled: {error}"), None))?
}

#[tauri::command]
async fn describe_installation(state: State<'_, AppState>, target: String) -> CmdResult<Value> {
    let cli = state.cli.clone();
    tauri::async_runtime::spawn_blocking(move || cli.describe_installation(&target))
        .await
        .map_err(|error| CmdError::failed(format!("describe command cancelled: {error}"), None))?
}

#[tauri::command]
async fn scan_folder(state: State<'_, AppState>, folder: String) -> CmdResult<Value> {
    let cli = state.cli.clone();
    tauri::async_runtime::spawn_blocking(move || cli.scan_folder(&folder))
        .await
        .map_err(|error| CmdError::failed(format!("scan command cancelled: {error}"), None))?
}

fn main() {
    let state = AppState {
        cli: Cli::beside_this_program(),
    };
    tauri::Builder::default()
        .plugin(plugin())
        .manage(state)
        .setup(|app| {
            let options = Options {
                material: Material::Opaque {
                    dark: DARK_GROUND,
                    light: LIGHT_GROUND,
                },
                reload_label: "Reload interface".into(),
                stopped_message: "The Vago window stopped responding. Reload it?".into(),
                lost_message: "The Vago window could not be restored. Vago will close.".into(),
                ..Options::for_app(app)?
            };
            open_main(app.handle(), options)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            startup,
            list_installations,
            describe_installation,
            scan_folder,
        ])
        .build(tauri::generate_context!())
        .expect("the Vago window failed to start")
        // Keep the app alive while imago-shell rebuilds the window after a WebView2 process loss.
        .run(on_run_event);
}

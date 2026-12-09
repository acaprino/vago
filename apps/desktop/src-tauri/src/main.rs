#![cfg_attr(windows, windows_subsystem = "windows")]
//! The Vago desktop window: Imago's native shell paired with the `vago` command line beside it.

mod cli;
mod error;

use cli::{Cli, StartupInfo};
use error::{CmdError, CmdResult};
use imago_shell::{DARK_GROUND, LIGHT_GROUND, Material, Options, on_run_event, open_main, plugin};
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
        .invoke_handler(tauri::generate_handler![startup])
        .build(tauri::generate_context!())
        .expect("the Vago window failed to start")
        // Keep the app alive while imago-shell rebuilds the window after a WebView2 process loss.
        .run(on_run_event);
}

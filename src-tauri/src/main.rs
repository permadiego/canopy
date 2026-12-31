#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod categories;
mod commands;
mod drives;
mod encode;
mod export;
mod filter;
mod queries;
mod state;
mod winutil;

#[cfg(test)]
mod tests_integracion;

use std::sync::Arc;

fn main() {
    drives::silence_critical_errors();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Arc::new(state::AppState::default()))
        .setup(|app| {
            // La ventana se crea aquí (create: false en tauri.conf.json) para poder abrir el
            // puerto de depuración de WebView2 solo con CANOPY_CDP=<puerto> (tools/cdp.py).
            let cfg = app.config().app.windows[0].clone();
            let mut win = tauri::WebviewWindowBuilder::from_config(app.handle(), &cfg)?;
            if let Ok(port) = std::env::var("CANOPY_CDP") {
                // Perfil aparte: WebView2 rechaza (ERROR_BUSY) otros argumentos sobre el normal.
                win = win.data_directory(std::env::temp_dir().join("canopy-cdp"));
                win = win.additional_browser_args(&format!(
                    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
                     --remote-debugging-port={port}"
                ));
            }
            win.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_drives,
            commands::is_admin,
            commands::relaunch_admin,
            commands::start_scan,
            commands::cancel_scan,
            commands::get_layout,
            commands::node_info,
            commands::ancestors,
            commands::top_files,
            commands::ext_stats,
            commands::open_node,
            commands::reveal_node,
            commands::trash_node,
            commands::export,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Canopy");
}

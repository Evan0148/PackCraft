mod commands;
mod dto;
mod state;
#[cfg(windows)]
mod updater;

use state::AppState;

#[cfg(windows)]
pub fn run_update_helper_if_requested() -> Option<i32> {
    updater::run_update_helper_if_requested()
}

pub fn run() {
    let builder = tauri::Builder::default().manage(AppState::default());
    #[cfg(windows)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updater::UpdateSession::default());

    builder
        .invoke_handler(tauri::generate_handler![
            #[cfg(windows)]
            updater::check_update,
            #[cfg(windows)]
            updater::install_update,
            commands::list_targets,
            commands::list_crosshair_presets,
            commands::search_items,
            commands::get_preview_item_texture,
            commands::analyze,
            commands::convert,
            commands::split_analyze,
            commands::split_block_previews,
            commands::split_run,
            commands::build_overlay,
            commands::verify,
            commands::cancel_job,
            commands::cancel_all_jobs,
            commands::active_jobs,
            commands::crosshair_load_builtin,
            commands::crosshair_generate,
            commands::crosshair_from_canvas,
            commands::crosshair_import,
            commands::prepare_icon,
            commands::discover_clients,
            commands::deploy_client,
            commands::load_settings,
            commands::save_settings,
            commands::get_app_info,
            commands::path_sizes,
            commands::pick_file,
            commands::pick_files,
            commands::pick_directory,
            commands::pick_save_path,
            commands::save_text_file,
            commands::save_binary_file,
            commands::reveal_path,
            commands::open_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ResourcePack Conversion");
}


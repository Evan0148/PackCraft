// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    if let Some(code) = rpc_desktop_lib::run_update_helper_if_requested() {
        std::process::exit(code);
    }
    rpc_desktop_lib::run()
}

// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Helper mode for the built-in diagnostic tasks: runs without starting the app.
    if let Some(code) = explainroo_studio_lib::selftest::from_args() {
        std::process::exit(code);
    }
    explainroo_studio_lib::run()
}

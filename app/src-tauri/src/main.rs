#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    hopway_lib::run_desktop_or_cli();
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|a| a == "--selftest") {
        binnacle_lib::selftest();
        return;
    }
    binnacle_lib::run()
}

// Shannon's entry point; everything is in lib.rs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    shannon_lib::run()
}

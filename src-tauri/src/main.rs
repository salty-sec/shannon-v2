// No console window beside the app (this only matters on Windows, which isn't a target yet).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

const HELP: &str = "Shannon

  shannon                 open the window
  shannon serve           run without a window, for a phone to connect to
  shannon pair            print a code that pairs a phone with the Shannon running here
  shannon phone-preview   the phone's interface in a window (for working on it)";

#[cfg(desktop)]
fn main() {
    let done = match std::env::args().nth(1).as_deref() {
        None => {
            shannon_lib::run();
            Ok(())
        }
        Some("serve") => tauri::async_runtime::block_on(shannon_lib::link::serve()),
        Some("pair") => shannon_lib::link::new_code()
            .map(|c| println!("Pairing code: {c} (it works for ten minutes)")),
        Some("phone-preview") => {
            shannon_lib::run_phone();
            Ok(())
        }
        Some("-h" | "--help" | "help") => {
            println!("{HELP}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command {other:?}\n\n{HELP}")),
    };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(mobile)]
fn main() {}

//! Shannon's back end. On a computer it runs Betty for each conversation and for a swarm (hub.rs, agent.rs, swarm.rs,
//! board.rs), answers the window's commands (desktop.rs) and, when the person turns it on, a phone's (link.rs). On a
//! phone it is the other end of that link (phone.rs).

#[cfg(desktop)]
pub mod agent;
#[cfg(desktop)]
pub mod awake;
#[cfg(desktop)]
pub mod board;
#[cfg(desktop)]
mod desktop;
mod device;
#[cfg(desktop)]
pub mod files;
#[cfg(desktop)]
pub mod glass;
#[cfg(desktop)]
pub mod history;
#[cfg(desktop)]
pub mod hub;
#[cfg(desktop)]
pub mod link;
#[cfg(desktop)]
pub mod machines;
#[cfg(desktop)]
mod mcp;
#[cfg(desktop)]
pub mod outbox;
mod phone;
#[cfg(desktop)]
pub mod preview;
#[cfg(desktop)]
pub mod repo;
#[cfg(desktop)]
pub mod ssh;
#[cfg(desktop)]
pub mod store;
#[cfg(desktop)]
pub mod swarm;
#[cfg(desktop)]
pub mod tools;
#[cfg(desktop)]
pub mod voice;

#[cfg(desktop)]
pub use desktop::run;

/// The phone's app: on Android, or in a window on a computer (`shannon phone-preview`) while working on it.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run_phone() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(device::plugin());
    builder
        .setup(|app| {
            #[cfg(desktop)]
            {
                // The preview's window, the size of a Pixel 9a's screen.
                use tauri::{LogicalSize, Manager};
                if let Some(w) = app.get_webview_window("main") {
                    w.set_min_size(None::<LogicalSize<f64>>)?;
                    w.set_size(LogicalSize::new(412.0, 892.0))?;
                }
            }
            phone::start(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            phone::phone_state,
            phone::phone_pair,
            phone::phone_forget,
            phone::phone_call,
            phone::phone_focus,
            phone::phone_retry,
            phone::phone_choose,
            phone::phone_save,
            phone::phone_open,
            phone::phone_route,
            phone::phone_theme,
            phone::phone_feel,
            phone::open_link,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Shannon");
}

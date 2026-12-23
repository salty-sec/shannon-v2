//! What the phone app needs from the device it runs on: Downloads, notifications, and staying connected while it is
//! off the screen. On Android this is the Kotlin plugin PhonePlugin.kt (in gen/android); in the preview window on a
//! computer, simple stand-ins.

use crate::phone::News;
use std::path::Path;
use tauri::AppHandle;

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use serde::Deserialize;
    use serde_json::{Value, json};
    use tauri::{
        Manager, Wry,
        plugin::{Builder, PluginHandle, TauriPlugin},
    };

    struct Device(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::new("phone")
            .setup(|app, api| {
                app.manage(Device(
                    api.register_android_plugin("dev.shannon.phone", "PhonePlugin")?,
                ));
                Ok(())
            })
            .build()
    }

    async fn ask<T: serde::de::DeserializeOwned>(
        app: &AppHandle,
        command: &str,
        args: Value,
    ) -> Result<T, String> {
        app.state::<Device>()
            .0
            .run_mobile_plugin_async(command, args)
            .await
            .map_err(|e| e.to_string())
    }

    fn tell(app: &AppHandle, command: &'static str, args: Value) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = ask::<Value>(&app, command, args).await;
        });
    }

    #[derive(Deserialize)]
    struct Saved {
        uri: String,
    }

    #[derive(Deserialize)]
    struct Route {
        route: Option<String>,
    }

    pub async fn save(app: &AppHandle, file: &Path, name: &str) -> Result<String, String> {
        ask::<Saved>(app, "save", json!({"file": file, "name": name}))
            .await
            .map(|s| s.uri)
    }

    pub async fn open(app: &AppHandle, uri: &str, name: &str, share: bool) -> Result<(), String> {
        ask::<Value>(
            app,
            "open",
            json!({"uri": uri, "name": name, "share": share}),
        )
        .await
        .map(|_| ())
    }

    pub async fn link(app: &AppHandle, url: &str) -> Result<(), String> {
        ask::<Value>(app, "link", json!({"url": url}))
            .await
            .map(|_| ())
    }

    pub fn theme(app: &AppHandle, theme: &str) {
        tell(app, "theme", json!({"what": theme}));
    }

    pub fn feel(app: &AppHandle, what: &str) {
        tell(app, "feel", json!({"what": what}));
    }

    pub fn notify(app: &AppHandle, n: &News) {
        tell(app, "notify", json!(n));
    }

    pub async fn start_watching(app: &AppHandle, text: &str) -> Result<(), String> {
        ask::<Value>(app, "startWatching", json!({"text": text}))
            .await
            .map(|_| ())
    }

    pub fn watching(app: &AppHandle, text: &str) {
        tell(app, "watching", json!({"text": text}));
    }

    pub fn stop_watching(app: &AppHandle) {
        tell(app, "stopWatching", json!({}));
    }

    pub async fn route(app: &AppHandle) -> Option<String> {
        ask::<Route>(app, "route", json!({})).await.ok()?.route
    }

    #[derive(Deserialize)]
    struct Name {
        name: String,
    }

    pub fn name(app: &AppHandle) -> String {
        app.state::<Device>()
            .0
            .run_mobile_plugin::<Name>("name", json!({}))
            .map(|n| n.name)
            .unwrap_or_else(|_| "Android phone".into())
    }
}
#[cfg(target_os = "android")]
pub use android::*;

#[cfg(not(target_os = "android"))]
mod preview {
    use super::*;

    pub async fn save(_: &AppHandle, file: &Path, name: &str) -> Result<String, String> {
        let dir = dirs::download_dir().unwrap_or_else(std::env::temp_dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let to = dir.join(Path::new(name).file_name().unwrap_or("file".as_ref()));
        std::fs::copy(file, &to).map_err(|e| e.to_string())?;
        println!("[phone] saved {}", to.display());
        Ok(to.display().to_string())
    }

    pub async fn open(_: &AppHandle, uri: &str, _: &str, share: bool) -> Result<(), String> {
        println!("[phone] {} {uri}", if share { "share" } else { "open" });
        Ok(())
    }

    pub async fn link(_: &AppHandle, url: &str) -> Result<(), String> {
        println!("[phone] link: {url}");
        Ok(())
    }

    pub fn theme(app: &AppHandle, theme: &str) {
        use tauri::{Manager, Theme};
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.set_theme(match theme {
                "dark" => Some(Theme::Dark),
                "light" => Some(Theme::Light),
                _ => None,
            });
        }
    }

    pub fn feel(_: &AppHandle, _: &str) {}

    pub fn notify(_: &AppHandle, n: &News) {
        println!("[phone] notification: {} / {}", n.title, n.text);
    }

    pub async fn start_watching(_: &AppHandle, _: &str) -> Result<(), String> {
        Ok(())
    }

    pub fn watching(_: &AppHandle, _: &str) {}

    pub fn stop_watching(_: &AppHandle) {}

    pub async fn route(_: &AppHandle) -> Option<String> {
        None
    }

    pub fn name(_: &AppHandle) -> String {
        "Phone preview".into()
    }
}
#[cfg(not(target_os = "android"))]
pub use preview::*;

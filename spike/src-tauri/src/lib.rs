use mise_core::{ParsedRecipe, parse_recipe};

#[tauri::command]
fn parse_pasted(text: String) -> ParsedRecipe {
    parse_recipe(&text)
}

/// Native Android alarms (src-tauri/android-src/MiseAlarm.kt).
#[cfg(target_os = "android")]
mod alarm {
    use tauri::{
        Manager, Runtime,
        plugin::{Builder, PluginHandle, TauriPlugin},
    };

    pub struct Alarm<R: Runtime>(pub PluginHandle<R>);

    pub fn init<R: Runtime>() -> TauriPlugin<R> {
        Builder::new("alarm")
            .setup(|app, api| {
                let handle = api.register_android_plugin("com.mversion.mise.spike", "AlarmPlugin")?;
                app.manage(Alarm(handle));
                Ok(())
            })
            .build()
    }
}

/// Forwards `cmd` (schedule, cancel, status, openFullScreenSettings) to the
/// Kotlin AlarmPlugin. Desktop has no native alarms; the app notifies itself.
#[tauri::command]
fn alarm(app: tauri::AppHandle, cmd: String, payload: serde_json::Value) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        app.state::<alarm::Alarm<tauri::Wry>>()
            .0
            .run_mobile_plugin::<serde_json::Value>(&cmd, payload)
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, cmd, payload);
        Err("native alarms are Android-only".into())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_google_auth::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(alarm::init());
    builder
        .invoke_handler(tauri::generate_handler![parse_pasted, alarm])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

// Picker desktop app: the Picker screens built into the program, plus the Picker agent.
// It works on this computer and the local network; the website is only used to sign in, to sync every
// 30 minutes, and when you press something that lives there (files, share links, users).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod ai;
mod secret;
mod site;

use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

// installed once; later versions arrive here, and only if they are signed with your key
async fn update(app: tauri::AppHandle) {
    let Ok(updater) = app.updater() else { return };
    let Ok(Some(new)) = updater.check().await else { return };
    let yes = app.dialog().message(format!("Picker {} is ready. Install it now?", new.version)).title("Update")
        .buttons(MessageDialogButtons::OkCancelCustom("Update".into(), "Later".into())).blocking_show();
    if !yes { return }
    agent::stop(&app);
    match new.download_and_install(|_, _| {}, || {}).await {
        Ok(()) => app.restart(),
        Err(e) => { app.dialog().message(format!("The update failed: {e}")).blocking_show(); }
    }
}

// "Pop out chat": the same window, made small and kept on top of everything
#[tauri::command]
fn mini(window: tauri::WebviewWindow, on: bool) -> Result<(), String> {
    let e = |e: tauri::Error| e.to_string();
    let (min, size) = if on { ((300.0, 380.0), (340.0, 500.0)) } else { ((380.0, 600.0), (1280.0, 820.0)) };
    if on { window.unmaximize().map_err(e)?; }
    window.set_min_size(Some(tauri::LogicalSize::new(min.0, min.1))).map_err(e)?;
    window.set_size(tauri::LogicalSize::new(size.0, size.1)).map_err(e)?;
    window.set_always_on_top(on).map_err(e)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") { let _ = w.unminimize(); let _ = w.set_focus(); }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(agent::Agent::default())
        .invoke_handler(tauri::generate_handler![agent::agent_info, agent::agent_set, agent::agent_host, agent::agent_job,
            agent::agent_picker, ai::groq_open, ai::groq_save, ai::groq_status, ai::groq_forget, ai::groq_chat, ai::groq_stt,
            site::site, site::site_upload, site::site_download, site::site_address, site::site_tts, mini, site::open_browser_login])
        .setup(|app| {
            let handle = app.handle().clone();
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Picker").inner_size(1280.0, 820.0).min_inner_size(380.0, 600.0)
                // "PickerApp" tells the screens to show the app's sign-in
                .user_agent(&format!("Mozilla/5.0 ({}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130 Safari/537.36 PickerApp/2.0", std::env::consts::OS))
                // the window only ever shows the built-in screens; web links open in the normal browser
                .on_navigation(move |url| {
                    if url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost") { return true }
                    if url.scheme() == "https" { let _ = handle.opener().open_url(url.as_str(), None::<&str>); }
                    false
                })
                .disable_drag_drop_handler() // so files can be dropped on the Files tab
                .build()?;
            agent::autostart(app.handle());
            tauri::async_runtime::spawn(update(app.handle().clone()));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while starting Picker")
        .run(|app, event| { if let RunEvent::Exit = event { agent::stop(app); } });
}

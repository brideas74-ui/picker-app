// Picker desktop app: the Picker screens built into the program, plus the Picker agent.
// It works on this computer and the local network; the website is only used to sign in, to sync every
// 30 minutes, and when you press something that lives there (files, share links, users).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod ai;
mod secret;
mod site;

use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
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

// the buttons of the app's own title bar
#[tauri::command]
fn win(window: tauri::WebviewWindow, a: String) -> Result<(), String> {
    match a.as_str() {
        "drag" => window.start_dragging(),
        "min" => window.minimize(),
        "max" => if window.is_maximized().unwrap_or(false) { window.unmaximize() } else { window.maximize() },
        "close" => window.close(),
        _ => Ok(()),
    }.map_err(|e| e.to_string())
}

#[derive(Default)]
struct Keys(std::sync::Mutex<Vec<Shortcut>>);

// registers the four shortcuts the page asks for; an empty list only lets go of them (while choosing new ones)
#[tauri::command]
fn shortcuts(app: tauri::AppHandle, list: Vec<String>) -> Result<(), String> {
    let new = list.iter().map(|k| k.parse::<Shortcut>().map_err(|_| format!("Not a shortcut: {k}"))).collect::<Result<Vec<_>, _>>()?;
    if !new.is_empty() && new.len() != 4 { return Err("Four shortcuts are needed".into()) }
    let _ = app.global_shortcut().unregister_all();
    let mut taken = Vec::new();
    for (i, k) in new.iter().enumerate() {
        if app.global_shortcut().register(*k).is_err() { taken.push(list[i].clone()); }
    }
    *app.state::<Keys>().0.lock().unwrap() = new;
    if taken.is_empty() { Ok(()) } else { Err(format!("Another program uses: {}", taken.join(", "))) }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") { let _ = w.unminimize(); let _ = w.set_focus(); }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // work from any program: Ctrl+Shift+Space talks (hold), E explains and Y translates the copied text
        .plugin(tauri_plugin_global_shortcut::Builder::new().with_handler(|app, key, event| {
            let Some(w) = app.get_webview_window("main") else { return };
            let down = event.state == ShortcutState::Pressed;
            // which of the person's four shortcuts was it: talk, explain, translate or stop
            let Some(i) = app.state::<Keys>().0.lock().unwrap().iter().position(|k| k == key) else { return };
            if i == 3 {
                if down {
                    agent::emergency(app);
                    let _ = w.eval("window.pickerEmergency&&pickerEmergency()");
                }
            } else if i == 0 {
                let _ = w.eval(&format!("window.pickerTalk&&pickerTalk({down})"));
            } else if down {
                let Ok(text) = app.clipboard().read_text() else { return };
                let Ok(text) = serde_json::to_string(&text) else { return };
                let _ = w.unminimize();
                let _ = w.set_focus();
                let _ = w.eval(&format!("window.pickerClip&&pickerClip({},{text})", i == 2));
            }
        }).build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(agent::Agent::default())
        .manage(Keys::default())
        .invoke_handler(tauri::generate_handler![agent::agent_info, agent::agent_set, agent::agent_host, agent::agent_job,
            agent::agent_picker, ai::groq_open, ai::groq_save, ai::groq_status, ai::groq_forget, ai::groq_chat, ai::groq_stt,
            site::site, site::site_upload, site::site_download, site::site_address, site::site_tts, mini, win, shortcuts, site::open_browser_login])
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
                .decorations(false) // the page draws its own title bar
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

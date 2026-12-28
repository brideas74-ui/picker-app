// Small secrets (AI key, site session, agent pairing) go to the system password store, never to the page.
use std::fs;
use tauri::{AppHandle, Manager};

fn entry(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new("app.picker.desktop", name).map_err(|e| e.to_string())
}
// Linux systems without a password store keep them in files only this user can read
#[cfg(target_os = "linux")]
fn file(app: &AppHandle, name: &str) -> Option<std::path::PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join(format!("{name}.key")))
}
pub fn load(app: &AppHandle, name: &str) -> Option<String> {
    if let Ok(v) = entry(name).and_then(|e| e.get_password().map_err(|e| e.to_string())) { return Some(v) }
    #[cfg(target_os = "linux")]
    { return fs::read_to_string(file(app, name)?).ok() }
    #[allow(unreachable_code)]
    { let _ = app.path(); None }
}
pub fn store(app: &AppHandle, name: &str, value: &str) -> Result<(), String> {
    let result = entry(name).and_then(|e| e.set_password(value).map_err(|e| e.to_string()));
    #[cfg(target_os = "linux")]
    if result.is_err() {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let file = file(app, name).ok_or("No settings folder")?;
        fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(file).map_err(|e| e.to_string())?;
        return f.write_all(value.as_bytes()).map_err(|e| e.to_string());
    }
    let _ = app;
    result
}
pub fn forget(app: &AppHandle, name: &str) {
    if let Ok(e) = entry(name) { let _ = e.delete_credential(); }
    #[cfg(target_os = "linux")]
    if let Some(f) = file(app, name) { let _ = fs::remove_file(f); }
    let _ = app.path();
}

// The only door to the website. The session cookie stays here; the page sees answers, never the cookie or the agent key.
use crate::{agent, secret};
use serde_json::{json, Value};
use std::{fs, time::Duration};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

// Built into the program: the page cannot send the app anywhere else.
pub const SITE: &str = match option_env!("PICKER_SITE") { Some(s) => s, None => "https://pickerai.netlify.app" };

const GET: &[&str] = &["/api/me", "/api/files", "/api/shares", "/api/admin/users"];
const POST: &[&str] = &["/api/login", "/api/logout", "/api/app/start", "/api/app/poll", "/api/sync", "/api/pair", "/api/unpair",
    "/api/del", "/api/share", "/api/unshare", "/api/delete-account", "/api/admin/block", "/api/page-reset"];

async fn request(app: &AppHandle, path: &str, body: Option<reqwest::multipart::Form>, data: Option<&Value>, post: bool) -> Result<reqwest::Response, String> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::none())
        .build().map_err(|e| e.to_string())?;
    let url = format!("{SITE}{path}");
    let mut r = if post { client.post(url).header("X-Picker", "1") } else { client.get(url) };
    if let Some(c) = secret::load(app, "session") { r = r.header("Cookie", format!("sid={c}")); }
    if let Some(f) = body { r = r.multipart(f); } else if let Some(d) = data { r = r.json(d); }
    let r = r.send().await.map_err(|_| "No connection to the site.".to_string())?;
    // keep or drop the session exactly as the site says
    for c in r.headers().get_all("set-cookie") {
        if let Some(v) = c.to_str().ok().and_then(|c| c.strip_prefix("sid=")) {
            let v = v.split(';').next().unwrap_or("");
            if v.is_empty() { secret::forget(app, "session") } else { secret::store(app, "session", v)? }
        }
    }
    Ok(r)
}

async fn answer(app: &AppHandle, path: &str, r: reqwest::Response) -> Value {
    let status = r.status().as_u16();
    let mut body: Value = r.json().await.unwrap_or_else(|_| json!({}));
    if status == 200 && path == "/api/sync" {
        agent::set_pairing(app, body["code"].as_str().zip(body["key"].as_str()));
        if let Some(o) = body.as_object_mut() { o.remove("key"); }
    }
    json!({ "status": status, "body": body })
}

#[tauri::command]
pub async fn site(app: AppHandle, path: String, data: Option<Value>) -> Result<Value, String> {
    let post = data.is_some();
    if !(if post { POST } else { GET }).contains(&path.as_str()) { return Err("Not available in the app".into()) }
    if path == "/api/logout" {
        secret::forget(&app, "session");
        agent::set_pairing(&app, None);
        return Ok(json!({ "status": 200, "body": { "ok": true } }));
    }
    let r = request(&app, &path, None, data.as_ref(), post).await?;
    Ok(answer(&app, &path, r).await)
}

#[tauri::command]
pub async fn site_upload(app: AppHandle, path: String, name: String, bytes: Vec<u8>) -> Result<Value, String> {
    if !["/api/upload", "/api/page"].contains(&path.as_str()) || bytes.len() > 4 * 1024 * 1024 { return Err("File is over 4 MB".into()) }
    let form = reqwest::multipart::Form::new().part("file", reqwest::multipart::Part::bytes(bytes).file_name(name));
    let r = request(&app, &path, Some(form), None, true).await?;
    Ok(answer(&app, &path, r).await)
}

// saves into the Downloads folder, never over an existing file
#[tauri::command]
pub async fn site_download(app: AppHandle, path: String, name: String) -> Result<String, String> {
    if !(path == "/api/page" || path.starts_with("/api/dl?n=")) { return Err("Not available".into()) }
    let r = request(&app, &path, None, None, false).await?;
    if !r.status().is_success() { return Err("The download failed.".into()) }
    let bytes = r.bytes().await.map_err(|_| "The download failed.".to_string())?;
    let clean: String = name.chars().filter(|c| c.is_alphanumeric() || " ._-".contains(*c)).take(60).collect();
    let clean = clean.trim().trim_start_matches('.').to_string();
    let clean = if clean.is_empty() { "picker-file".to_string() } else { clean };
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut target = dir.join(&clean);
    for i in 1.. {
        if !target.exists() { break }
        target = dir.join(format!("{i}-{clean}"));
    }
    fs::write(&target, &bytes).map_err(|e| e.to_string())?;
    Ok(target.display().to_string())
}

#[tauri::command]
pub fn open_browser_login(app: AppHandle) -> Result<(), String> {
    app.opener().open_url(format!("{SITE}/?app"), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn site_address() -> &'static str { SITE }

// the natural voice is made on the site; only the words to be spoken are sent
#[tauri::command]
pub async fn site_tts(app: AppHandle, data: Value) -> Result<tauri::ipc::Response, String> {
    let r = request(&app, "/api/tts", None, Some(&data), true).await?;
    if !r.status().is_success() { return Err("Natural voice is not available".into()) }
    let bytes = r.bytes().await.map_err(|_| "Natural voice is not available".to_string())?;
    Ok(tauri::ipc::Response::new(bytes.to_vec()))
}

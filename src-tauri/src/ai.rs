// The person's own Groq key. It stays on this computer and never goes back to the page.
use crate::secret;
use serde_json::{json, Value};
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

const GROQ: &str = match option_env!("PICKER_GROQ") { Some(s) => s, None => "https://api.groq.com" };
const KEYS_PAGE: &str = "https://console.groq.com/keys";

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn groq_open(app: AppHandle) -> Result<(), String> {
    app.opener().open_url(KEYS_PAGE, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn groq_save(app: AppHandle, key: String) -> Result<(), String> {
    let key = key.trim();
    if !(key.starts_with("gsk_") && (20..=200).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
        return Err("That does not look like a Groq key. It starts with gsk_".into());
    }
    let r = client()?.get(format!("{GROQ}/openai/v1/models")).bearer_auth(key).send().await
        .map_err(|_| "Could not reach Groq. Check your internet connection.".to_string())?;
    if !r.status().is_success() { return Err("Groq did not accept this key.".into()) }
    secret::store(&app, "groq", key)
}

#[tauri::command]
pub fn groq_status(app: AppHandle) -> Option<String> {
    secret::load(&app, "groq").map(|k| k[k.len().saturating_sub(4)..].to_string()) // only the last four characters
}

#[tauri::command]
pub fn groq_forget(app: AppHandle) { secret::forget(&app, "groq") }

// problems come back as {status, retry, error} so the page can say when a limit ends
fn problem(status: u16, retry: u64) -> Value {
    let error = match status {
        0 => "Could not reach Groq.".to_string(),
        401 => "Groq did not accept your key. Remove it and add a new one.".to_string(),
        429 => "Groq free limit reached".to_string(),
        n => format!("Groq error {n}"),
    };
    json!({ "status": status, "retry": retry, "error": error })
}
fn retry_after(r: &reqwest::Response) -> u64 {
    r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<f64>().ok()).map_or(60, |s| s.ceil() as u64)
}

#[tauri::command]
pub async fn groq_chat(app: AppHandle, system: String, turns: Vec<Value>, model: String, tokens: u32, temp: f32, as_json: bool) -> Result<String, Value> {
    let key = secret::load(&app, "groq").ok_or_else(|| json!({ "status": 401, "error": "Add your AI key first (Ask tab)." }))?;
    let mut messages = vec![json!({ "role": "system", "content": system })];
    messages.extend(turns);
    let model = if model == "smart" { "openai/gpt-oss-120b" } else { "openai/gpt-oss-20b" };
    let mut body = json!({ "model": model, "messages": messages, "max_completion_tokens": tokens.min(2000),
        "temperature": temp, "reasoning_effort": "low", "include_reasoning": false });
    if as_json { body["response_format"] = json!({ "type": "json_object" }); }
    let r = client().map_err(|_| problem(0, 0))?.post(format!("{GROQ}/openai/v1/chat/completions")).bearer_auth(key)
        .json(&body).send().await.map_err(|_| problem(0, 0))?;
    if r.status().as_u16() != 200 { return Err(problem(r.status().as_u16(), retry_after(&r))) }
    let v: Value = r.json().await.map_err(|_| problem(0, 0))?;
    Ok(v["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string())
}

// speech to text for the hold-to-talk button (Groq Whisper)
#[tauri::command]
pub async fn groq_stt(app: AppHandle, audio: Vec<u8>, name: String, lang: String) -> Result<String, Value> {
    let key = secret::load(&app, "groq").ok_or_else(|| json!({ "status": 401, "error": "Add your AI key first (Ask tab)." }))?;
    if audio.is_empty() || audio.len() > 2 * 1024 * 1024 { return Err(json!({ "status": 400, "error": "Recording is too long" })) }
    let mut form = reqwest::multipart::Form::new().text("model", "whisper-large-v3-turbo").text("temperature", "0")
        .part("file", reqwest::multipart::Part::bytes(audio).file_name(name));
    if lang == "tr" { form = form.text("language", "tr"); }
    let r = client().map_err(|_| problem(0, 0))?.post(format!("{GROQ}/openai/v1/audio/transcriptions")).bearer_auth(key)
        .multipart(form).send().await.map_err(|_| problem(0, 0))?;
    if r.status().as_u16() != 200 { return Err(problem(r.status().as_u16(), retry_after(&r))) }
    let v: Value = r.json().await.map_err(|_| problem(0, 0))?;
    Ok(v["text"].as_str().unwrap_or("").trim().chars().take(500).collect())
}

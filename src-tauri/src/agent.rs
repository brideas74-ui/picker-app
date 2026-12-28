// The Picker agent: a helper program that types, clicks and reads the screen, and holds the local link to Picker.
// It runs only while it is switched on. It talks to this program alone, over its input and output.
use crate::secret;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, fs, io::{BufRead, BufReader, Write}, path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio}, sync::{mpsc, Mutex}, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Settings { pub consent: bool, pub on: bool, pub host: String }

#[derive(Default)]
struct Running { child: Option<Child>, input: Option<ChildStdin>, picker: bool, run: u64, waiting: HashMap<String, mpsc::Sender<Value>> }

#[derive(Default)]
pub struct Agent(Mutex<Running>);

fn settings_file(app: &AppHandle) -> Option<PathBuf> { app.path().app_config_dir().ok().map(|d| d.join("agent.json")) }
pub fn settings(app: &AppHandle) -> Settings {
    settings_file(app).and_then(|f| fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
fn save(app: &AppHandle, s: &Settings) {
    if let Some(f) = settings_file(app) {
        let _ = fs::create_dir_all(f.parent().unwrap());
        let _ = fs::write(f, serde_json::to_string(s).unwrap());
    }
}

fn valid(code: &str, key: &str) -> bool {
    code.len() == 8 && code.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())
}
fn pairing(app: &AppHandle) -> Option<(String, String)> {
    let v = secret::load(app, "pair")?;
    let (code, key) = v.split_once(':')?;
    valid(code, key).then(|| (code.to_string(), key.to_string()))
}

pub fn stop(app: &AppHandle) {
    let agent = app.state::<Agent>();
    let (child, input) = {
        let mut r = agent.0.lock().unwrap();
        r.run += 1;
        r.picker = false;
        r.waiting.clear();
        (r.child.take(), r.input.take())
    };
    drop(input); // the agent quits when its input closes
    if let Some(mut child) = child {
        std::thread::sleep(Duration::from_millis(400));
        let _ = child.kill();
        let _ = child.wait();
    }
}

// Emergency stop: ends the agent and everything it started, at once. It stays off until turned on again.
pub fn emergency(app: &AppHandle) {
    let pid = app.state::<Agent>().0.lock().unwrap().child.as_ref().map(|c| c.id().to_string());
    if let Some(pid) = pid {
        // the packed agent runs as a child of the program we started, so end the whole family
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = Command::new("taskkill").args(["/T", "/F", "/PID", pid.as_str()]).creation_flags(0x0800_0000).status();
        }
        #[cfg(not(windows))]
        { let _ = Command::new("pkill").args(["-KILL", "-P", pid.as_str()]).status(); }
        if let Some(c) = app.state::<Agent>().0.lock().unwrap().child.as_mut() { let _ = c.kill(); }
    }
    let mut s = settings(app);
    s.on = false;
    save(app, &s);
    stop(app);
}

fn start(app: &AppHandle) -> Result<(), String> {
    stop(app);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let program = exe.with_file_name(if cfg!(windows) { "picker-agent.exe" } else { "picker-agent" });
    let dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut log = fs::File::create(dir.join("agent.log")).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(program);
    cmd.env("PICKER_APP", "1").env("PICKER_HOST", settings(app).host)
        .env_remove("PICKER_KEY").env_remove("PICKER_CODE")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(log.try_clone().map_err(|e| e.to_string())?);
    if let Some((code, key)) = pairing(app) { cmd.env("PICKER_CODE", code).env("PICKER_KEY", key); }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let mut child = cmd.spawn().map_err(|e| format!("The agent did not start: {e}"))?;
    let out = child.stdout.take().ok_or("No output")?;
    let agent = app.state::<Agent>();
    let run = {
        let mut r = agent.0.lock().unwrap();
        r.input = child.stdin.take();
        r.child = Some(child);
        r.run
    };
    let app = app.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(out).split(b'\n') {
            let Ok(line) = line else { break };
            let line = String::from_utf8_lossy(&line).trim_end().to_string();
            let Some(msg) = line.strip_prefix('@').and_then(|j| serde_json::from_str::<Value>(j).ok()) else {
                if !line.is_empty() { let _ = writeln!(log, "{line}"); }
                continue;
            };
            let agent = app.state::<Agent>();
            {
                let mut r = agent.0.lock().unwrap();
                if r.run != run { return }
                if msg["t"] == "picker" { r.picker = msg["on"] == true; }
                if msg["t"] == "result" {
                    if let Some(tx) = msg["result"]["id"].as_str().and_then(|id| r.waiting.remove(id)) { let _ = tx.send(msg["result"].clone()); }
                    continue;
                }
            }
            let _ = app.emit("agent", msg);
        }
        // it ended by itself
        let agent = app.state::<Agent>();
        let ours = { let r = agent.0.lock().unwrap(); r.run == run };
        if ours { let _ = app.emit("agent", json!({ "t": "stopped" })); }
    });
    Ok(())
}

fn send(agent: &Agent, msg: Value) -> Result<(), String> {
    let mut r = agent.0.lock().unwrap();
    let input = r.input.as_mut().ok_or("The agent is off.")?;
    writeln!(input, "{msg}").and_then(|_| input.flush()).map_err(|_| "The agent stopped.".to_string())
}

fn info(app: &AppHandle) -> Value {
    let agent = app.state::<Agent>();
    let (running, picker) = {
        let mut r = agent.0.lock().unwrap();
        (r.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))), r.picker)
    };
    let s = settings(app);
    json!({ "os": std::env::consts::OS, "version": app.package_info().version.to_string(),
        "on": s.on, "running": running, "picker": running && picker, "host": s.host,
        "paired": pairing(app).map(|p| p.0) })
}

#[tauri::command]
pub fn agent_info(app: AppHandle) -> Value { info(&app) }

#[tauri::command]
pub async fn agent_set(app: AppHandle, on: bool) -> Result<Value, String> {
    let mut s = settings(&app);
    if on {
        if !s.consent {
            // asked once, in a native window the page cannot click
            let ok = app.dialog()
                .message("Let Picker control this computer?\n\nThe Picker agent can open apps and sites, press keys, type, click and read the screen, when asked in this app or from your Picker.\n\nYou can switch it off at any time.")
                .title("Picker agent")
                .buttons(MessageDialogButtons::OkCancelCustom("Allow".into(), "Don't allow".into()))
                .blocking_show();
            if !ok { return Err("Not allowed".into()); }
            s.consent = true;
        }
        s.on = true;
        save(&app, &s);
        start(&app)?;
    } else {
        s.on = false;
        save(&app, &s);
        stop(&app);
    }
    Ok(info(&app))
}

// the address of Picker on the local network, as typed by the person or reported by the site
#[tauri::command]
pub fn agent_host(app: AppHandle, agent: State<Agent>, host: String) -> Result<(), String> {
    let host = host.trim().to_string();
    if host.len() > 60 || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') { return Err("That is not an address".into()) }
    let mut s = settings(&app);
    if s.host != host {
        s.host = host.clone();
        save(&app, &s);
        let _ = send(&agent, json!({ "t": "host", "host": host }));
    }
    Ok(())
}

// the pairing that came from the site; a change restarts the agent with it
pub fn set_pairing(app: &AppHandle, pair: Option<(&str, &str)>) {
    let new = pair.filter(|(c, k)| valid(c, k));
    let old = pairing(app);
    if old.as_ref().map(|(c, k)| (c.as_str(), k.as_str())) == new { return }
    match new {
        Some((code, key)) => { let _ = secret::store(app, "pair", &format!("{code}:{key}")); }
        None => secret::forget(app, "pair"),
    }
    if settings(app).on { let _ = start(app); }
}

// one approved job; the answer is what happened
#[tauri::command]
pub async fn agent_job(app: AppHandle, id: String, steps: Vec<Value>) -> Result<Value, String> {
    if steps.len() > 8 { return Err("Too many steps".into()) }
    let does = |names: &[&str]| steps.iter().any(|s| s["do"].as_str().is_some_and(|d| names.contains(&d)));
    let media = |s: &Value| s["combo"].as_str().is_some_and(|c| c.starts_with("volume") || ["mute", "playpause", "nexttrack", "win+d", "alt+tab"].contains(&c));
    let needs_front = does(&["type", "click", "click_number", "show_numbers", "read_screen"]) || steps.iter().any(|s| s["do"] == "keys" && !media(s));
    // Windows finds the window you used before by itself; elsewhere this window steps aside
    let window = app.get_webview_window("main").filter(|_| needs_front && !cfg!(windows));
    if let Some(w) = &window { let _ = w.minimize(); tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(600))).await.ok(); }

    let (tx, rx) = mpsc::channel();
    let agent = app.state::<Agent>();
    agent.0.lock().unwrap().waiting.insert(id.clone(), tx);
    send(&agent, json!({ "t": "job", "id": id, "steps": steps }))?;
    let result = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(120))).await
        .map_err(|e| e.to_string())?.map_err(|_| "The agent did not answer.".to_string());
    agent.0.lock().unwrap().waiting.remove(&id);
    if let Some(w) = &window { if does(&["read_screen"]) { let _ = w.unminimize(); let _ = w.set_focus(); } }
    result
}

// a line for Picker itself (message, networks, remote mouse, the answer to its question)
#[tauri::command]
pub fn agent_picker(agent: State<Agent>, line: String) -> Result<(), String> {
    if !agent.0.lock().unwrap().picker { return Err("Picker is not connected. Open PickAI on it, on the same WiFi.".into()) }
    if line.len() > 300 || line.contains(['\n', '\r']) || !(line == "GET" || line.starts_with("CMD ") || line.starts_with("EV ") || line.starts_with("A ")) {
        return Err("Too long".into());
    }
    send(&agent, json!({ "t": "picker", "line": line }))
}

pub fn autostart(app: &AppHandle) { if settings(app).on && settings(app).consent { let _ = start(app); } }

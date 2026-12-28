fn main() {
    // only these commands exist, and each one needs a permission from capabilities/
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&["agent_info", "agent_set", "agent_host", "agent_job", "agent_picker",
            "groq_open", "groq_save", "groq_status", "groq_forget", "groq_chat", "groq_stt",
            "site", "site_upload", "site_download", "site_address", "open_browser_login",
            "site_tts", "mini", "win", "shortcuts"]),
    ))
    .expect("tauri build failed");
}

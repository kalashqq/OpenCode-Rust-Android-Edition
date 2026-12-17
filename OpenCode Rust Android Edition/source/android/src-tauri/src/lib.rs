pub mod agent;
pub mod db;
pub mod files;
pub mod mcp;
pub mod provider;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
#[tauri::mobile_entry_point]
pub fn run() {
    android::start()
}
pub mod plugins;

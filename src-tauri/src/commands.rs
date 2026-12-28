#[cfg(target_os = "macos")]
use std::process::Command;

use portshift_core::{wol, AppConfig, DiagnosticError, ProbeReport, SwitchResult};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;

use crate::state::AppState;
use crate::{show_hud, sync_global_shortcuts};

fn map_err(err: portshift_core::PortShiftError) -> String {
    let diag: DiagnosticError = err.into();
    serde_json::to_string(&diag).unwrap_or(diag.message)
}

#[tauri::command]
pub fn probe_displays(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ProbeReport, String> {
    let config = state.config.lock().unwrap().clone();
    let report = state.controller.probe_all(&config).map_err(map_err)?;
    *state.last_probe.lock().unwrap() = Some(report.clone());
    let _ = app.emit("portshift:probe-updated", &report);
    Ok(report)
}

#[tauri::command]
pub fn get_cached_probe(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ProbeReport, String> {
    if let Some(cached) = state.last_probe.lock().unwrap().clone() {
        return Ok(cached);
    }
    probe_displays(app, state)
}

#[tauri::command]
pub fn switch_input(
    app: AppHandle,
    state: State<'_, AppState>,
    display_id: Option<String>,
    target_code: u16,
    trigger_wol: bool,
) -> Result<SwitchResult, String> {
    let config = state.config.lock().unwrap().clone();

    match state
        .controller
        .switch_input(display_id.as_deref(), target_code, &config, trigger_wol)
    {
        Ok(res) => {
            if config.general.show_hud {
                let sub = format!(
                    "{} · VCP 0x60 → {} ({}){}",
                    res.display_name,
                    res.target_code,
                    res.target_hex,
                    if res.wol_sent { " · 已发送 WOL" } else { "" }
                );
                show_hud(
                    &app,
                    &state,
                    format!("正在切往 {}", res.target_label),
                    sub,
                    "success",
                );
            }
            let _ = app.emit("portshift:switched", &res);
            Ok(res)
        }
        Err(err) => {
            let diag: DiagnosticError = err.into();
            if config.general.show_hud {
                show_hud(
                    &app,
                    &state,
                    "DDC/CI 切屏失败".to_string(),
                    diag.hint.clone().unwrap_or_else(|| diag.message.clone()),
                    "error",
                );
            }
            Err(serde_json::to_string(&diag).unwrap_or(diag.message))
        }
    }
}

#[tauri::command]
pub fn set_brightness(
    state: State<'_, AppState>,
    display_id: Option<String>,
    value: u16,
) -> Result<u16, String> {
    let ddc_cfg = state.config.lock().unwrap().display.clone();
    state
        .controller
        .set_brightness(display_id.as_deref(), value, &ddc_cfg)
        .map_err(map_err)
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
pub fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    new_config: AppConfig,
) -> Result<AppConfig, String> {
    new_config.save_default().map_err(map_err)?;
    *state.config.lock().unwrap() = new_config.clone();

    // Sync autostart status with OS (non-fatal if unsupported in dev environment)
    let autostart_manager = app.autolaunch();
    if new_config.general.autostart {
        let _ = autostart_manager.enable();
    } else {
        let _ = autostart_manager.disable();
    }

    // Re-register global shortcuts cleanly
    if let Err(err) = sync_global_shortcuts(&app, &new_config) {
        log::warn!("Failed to sync global shortcuts: {err}");
    }

    let _ = app.emit("portshift:config-updated", &new_config);
    Ok(new_config)
}

#[tauri::command]
pub fn export_peer_config(state: State<'_, AppState>) -> Result<String, String> {
    let cfg = state.config.lock().unwrap().clone();
    let peer = cfg.generate_peer_config();
    peer.to_toml_string().map_err(map_err)
}

#[tauri::command]
pub fn import_config_toml(
    app: AppHandle,
    state: State<'_, AppState>,
    toml_str: String,
) -> Result<AppConfig, String> {
    let parsed = AppConfig::from_toml_str(&toml_str).map_err(map_err)?;
    save_config(app, state, parsed)
}

#[tauri::command]
pub fn send_test_wol(
    app: AppHandle,
    state: State<'_, AppState>,
    mac: String,
    broadcast: Option<String>,
) -> Result<(), String> {
    wol::send_magic_packet(&mac, broadcast.as_deref()).map_err(map_err)?;
    show_hud(
        &app,
        &state,
        "WOL 测试魔术包已发送".to_string(),
        format!(
            "目标 MAC: {} → {}",
            mac.trim(),
            broadcast
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("255.255.255.255:9")
        ),
        "success",
    );
    Ok(())
}

#[tauri::command]
pub fn get_config_path() -> String {
    AppConfig::default_path().to_string_lossy().to_string()
}

#[tauri::command]
pub fn open_main_window(app: AppHandle, view: String) -> Result<(), String> {
    if let Some(popover) = app.get_webview_window("popover") {
        let _ = popover.hide();
    }

    if let Some(win) = app.get_webview_window("main") {
        let target_view = if view == "wizard" { "wizard" } else { "settings" };
        let title = if target_view == "wizard" {
            "PortShift 首次配置向导"
        } else {
            "PortShift 设置"
        };
        let _ = win.set_title(title);
        let _ = app.emit("portshift:navigate", target_view);
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub fn hide_popover(app: AppHandle) {
    if let Some(popover) = app.get_webview_window("popover") {
        let _ = popover.hide();
    }
}

#[tauri::command]
pub fn open_accessibility_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

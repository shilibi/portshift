mod commands;
mod state;

use std::collections::HashSet;
use std::thread;
use std::time::Duration;

use portshift_core::{AppConfig, DiagnosticError};
use serde::Serialize;
use state::AppState;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Debug, Clone, Serialize)]
pub struct HudPayload {
    pub title: String,
    pub subtitle: String,
    pub kind: String,
}

pub fn show_hud(
    app: &AppHandle,
    state: &AppState,
    title: String,
    subtitle: String,
    kind: &str,
) {
    let payload = HudPayload {
        title,
        subtitle,
        kind: kind.to_string(),
    };
    let _ = app.emit("portshift:hud", &payload);

    let generation = state.next_hud_generation();

    if let Some(hud) = app.get_webview_window("hud") {
        let _ = hud.set_ignore_cursor_events(true);
        if let Ok(Some(monitor)) = hud.primary_monitor() {
            let screen = monitor.size();
            let scale = monitor.scale_factor();
            let hud_w = (380.0 * scale) as i32;
            let hud_h = (84.0 * scale) as i32;
            let x = (screen.width as i32 - hud_w) / 2;
            let y = screen.height as i32 - hud_h - (68.0 * scale) as i32;
            let _ = hud.set_position(PhysicalPosition::new(x, y));
        }
        let _ = hud.show();

        let app_clone = app.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(1800));
            let st = app_clone.state::<AppState>();
            if st.current_hud_generation() == generation {
                if let Some(h) = app_clone.get_webview_window("hud") {
                    let _ = h.hide();
                }
            }
        });
    }
}

/// Normalizes cross-platform shortcut strings (e.g. `Ctrl+Alt+S`, `⌃⌥S`) into Tauri's format.
pub fn normalize_shortcut(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed
        .replace("⌃", "Control+")
        .replace("⌥", "Alt+")
        .replace("⇧", "Shift+")
        .replace("⌘", "Super+")
        .replace("Option", "Alt")
        .replace("Ctrl", "Control")
        .replace("Cmd", "Super")
        .replace("++", "+")
}

pub fn sync_global_shortcuts(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let mut registered: HashSet<String> = HashSet::new();

    // Register primary symmetric blind-switch hotkey
    let primary = normalize_shortcut(&config.hotkey.switch_target);
    if !primary.is_empty() {
        if let Some(target_code) = config.hotkey.target_input {
            let app_handle = app.clone();
            gs.on_shortcut(primary.as_str(), move |_app, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    let handle = app_handle.clone();
                    thread::spawn(move || {
                        trigger_hotkey_switch(&handle, None, target_code, true);
                    });
                }
            })
            .map_err(|e| format!("注册主快捷键 {primary} 失败: {e}"))?;
            registered.insert(primary.to_ascii_lowercase());
        }
    }

    // Register per-display direct input hotkeys (and legacy global direct_hotkeys fallback)
    for binding in config.collect_direct_hotkeys() {
        let normalized = normalize_shortcut(&binding.shortcut);
        let dedup_key = normalized.to_ascii_lowercase();
        if normalized.is_empty() || !registered.insert(dedup_key) {
            if !normalized.is_empty() {
                log::warn!(
                    "跳过重复快捷键 {normalized} (display={:?}, code={})",
                    binding.display_selector,
                    binding.input_code
                );
            }
            continue;
        }

        let app_handle = app.clone();
        let display_selector = binding.display_selector.clone();
        let code = binding.input_code;
        if let Err(err) = gs.on_shortcut(normalized.as_str(), move |_app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let handle = app_handle.clone();
                let sel = display_selector.clone();
                thread::spawn(move || {
                    trigger_hotkey_switch(&handle, sel, code, true);
                });
            }
        }) {
            log::warn!(
                "注册直达快捷键 {normalized} (display={:?}, code={code}) 失败: {err}",
                binding.display_selector
            );
        }
    }

    Ok(())
}

fn trigger_hotkey_switch(
    app: &AppHandle,
    display_selector: Option<String>,
    target_code: u16,
    trigger_wol: bool,
) {
    let state = app.state::<AppState>();
    let config = state.config.lock().unwrap().clone();

    // Fast-path: resolve cached display ID & friendly name if we already probed displays.
    let (effective_selector, cached_display_name) = {
        let cached = state.last_probe.lock().unwrap();
        match (display_selector.as_deref(), cached.as_ref()) {
            (Some(sel), Some(report)) => {
                if let Some(found) = report.displays.iter().find(|d| {
                    d.id.eq_ignore_ascii_case(sel) || d.name.eq_ignore_ascii_case(sel)
                }) {
                    (Some(found.id.clone()), Some(found.name.clone()))
                } else {
                    (display_selector.clone(), Some(sel.to_string()))
                }
            }
            (Some(sel), None) => (display_selector.clone(), Some(sel.to_string())),
            (None, _) => (None, None),
        }
    };

    if config.general.show_hud {
        let info_title = match &cached_display_name {
            Some(name) => format!("正在切换 {name} (0x{target_code:02X})..."),
            None => format!("正在切换输入源 (0x{target_code:02X})..."),
        };
        show_hud(
            app,
            &state,
            info_title,
            "正在发送 DDC/CI 指令".to_string(),
            "info",
        );
    }

    match state.controller.switch_input(
        effective_selector.as_deref(),
        target_code,
        &config,
        trigger_wol,
    ) {
        Ok(res) => {
            if config.general.show_hud {
                let display_label = cached_display_name.unwrap_or_else(|| res.display_name.clone());
                show_hud(
                    app,
                    &state,
                    format!("已切往 {}", res.target_label),
                    format!(
                        "{} · VCP 0x60 → {} ({}){}",
                        display_label,
                        res.target_code,
                        res.target_hex,
                        if res.wol_sent { " · 已发送 WOL" } else { "" }
                    ),
                    "success",
                );
            }
            let _ = app.emit("portshift:switched", &res);
        }
        Err(err) => {
            let diag: DiagnosticError = err.into();
            if config.general.show_hud {
                show_hud(
                    app,
                    &state,
                    "DDC/CI 切屏失败".to_string(),
                    diag.hint.unwrap_or(diag.message),
                    "error",
                );
            }
        }
    }
}

fn toggle_popover_at_tray(app: &AppHandle, rect: tauri::Rect) {
    let Some(popover) = app.get_webview_window("popover") else {
        return;
    };

    if popover.is_visible().unwrap_or(false) {
        let _ = popover.hide();
        return;
    }

    let scale = popover.scale_factor().unwrap_or(1.0);
    let pop_size = popover
        .outer_size()
        .unwrap_or(tauri::PhysicalSize::new((328.0 * scale) as u32, (430.0 * scale) as u32));

    let tray_pos = rect.position.to_physical::<i32>(scale);
    let tray_size = rect.size.to_physical::<u32>(scale);

    let mut x = tray_pos.x + (tray_size.width as i32 / 2) - (pop_size.width as i32 / 2);
    let mut y = if cfg!(target_os = "macos") {
        tray_pos.y + tray_size.height as i32 + (6.0 * scale) as i32
    } else {
        tray_pos.y - pop_size.height as i32 - (8.0 * scale) as i32
    };

    if let Ok(Some(monitor)) = popover.current_monitor() {
        let mon_pos = monitor.position();
        let mon_size = monitor.size();
        let min_x = mon_pos.x + (8.0 * scale) as i32;
        let max_x = mon_pos.x + mon_size.width as i32 - pop_size.width as i32 - (8.0 * scale) as i32;
        x = x.clamp(min_x, max_x.max(min_x));
        if y < mon_pos.y {
            y = tray_pos.y + tray_size.height as i32 + (6.0 * scale) as i32;
        }
    }

    let _ = popover.set_position(PhysicalPosition::new(x, y));
    let _ = popover.show();
    let _ = popover.set_focus();
    let _ = app.emit("portshift:popover-opened", ());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .manage(AppState::new())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }

            // Build system tray context menu
            let item_popover = MenuItem::with_id(app, "open_popover", "打开快速切换面板", true, None::<&str>)?;
            let item_settings = MenuItem::with_id(app, "open_settings", "偏好设置…", true, None::<&str>)?;
            let item_wizard = MenuItem::with_id(app, "open_wizard", "运行自动探测向导", true, None::<&str>)?;
            let item_reprobe = MenuItem::with_id(app, "reprobe", "重新探测显示器", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let item_quit = MenuItem::with_id(app, "quit", "退出 PortShift", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &item_popover,
                    &item_settings,
                    &item_wizard,
                    &item_reprobe,
                    &sep,
                    &item_quit,
                ],
            )?;

            let mut tray_builder = TrayIconBuilder::with_id("portshift-tray")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("PortShift — 显示器输入源一键切换")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open_popover" => {
                        if let Some(pop) = app.get_webview_window("popover") {
                            let _ = pop.show();
                            let _ = pop.set_focus();
                        }
                    }
                    "open_settings" => {
                        let _ = commands::open_main_window(app.clone(), "settings".to_string());
                    }
                    "open_wizard" => {
                        let _ = commands::open_main_window(app.clone(), "wizard".to_string());
                    }
                    "reprobe" => {
                        let handle = app.clone();
                        thread::spawn(move || {
                            let state = handle.state::<AppState>();
                            let cfg = state.config.lock().unwrap().clone();
                            if let Ok(report) = state.controller.probe_all(&cfg) {
                                *state.last_probe.lock().unwrap() = Some(report.clone());
                                let _ = handle.emit("portshift:probe-updated", &report);
                                show_hud(
                                    &handle,
                                    &state,
                                    "已刷新显示器列表".to_string(),
                                    format!("检测到 {} 台外接显示器", report.displays.len()),
                                    "success",
                                );
                            }
                        });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        toggle_popover_at_tray(tray.app_handle(), rect);
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                #[cfg(target_os = "macos")]
                {
                    tray_builder = tray_builder.icon_templated(icon);
                }
                #[cfg(not(target_os = "macos"))]
                {
                    tray_builder = tray_builder.icon(icon);
                }
            }

            let _tray = tray_builder.build(app)?;

            // Hide popover automatically on focus loss; hide main settings window on close
            if let Some(popover) = app.get_webview_window("popover") {
                let pop_clone = popover.clone();
                popover.on_window_event(move |event| {
                    if let WindowEvent::Focused(false) = event {
                        let _ = pop_clone.hide();
                    }
                });
            }

            if let Some(main_win) = app.get_webview_window("main") {
                let win_clone = main_win.clone();
                main_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = win_clone.hide();
                    }
                });
            }

            // Register saved global shortcuts
            let initial_cfg = app.state::<AppState>().config.lock().unwrap().clone();
            if let Err(err) = sync_global_shortcuts(app.handle(), &initial_cfg) {
                log::warn!("Initial shortcut registration warning: {err}");
            }

            // Open onboarding wizard automatically on first launch
            if !initial_cfg.general.onboarding_completed {
                let _ = commands::open_main_window(app.handle().clone(), "wizard".to_string());
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::probe_displays,
            commands::get_cached_probe,
            commands::switch_input,
            commands::set_brightness,
            commands::get_config,
            commands::save_config,
            commands::export_peer_config,
            commands::import_config_toml,
            commands::send_test_wol,
            commands::get_config_path,
            commands::open_main_window,
            commands::hide_popover,
            commands::open_accessibility_settings,
            commands::quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PortShift application");
}

#[cfg(test)]
mod tests {
    use super::normalize_shortcut;

    #[test]
    fn normalizes_macos_and_windows_shortcuts() {
        assert_eq!(normalize_shortcut("Ctrl+Alt+S"), "Control+Alt+S");
        assert_eq!(normalize_shortcut("⌃⌥S"), "Control+Alt+S");
        assert_eq!(normalize_shortcut("Cmd+Option+1"), "Super+Alt+1");
        assert_eq!(normalize_shortcut("  "), "");
    }
}

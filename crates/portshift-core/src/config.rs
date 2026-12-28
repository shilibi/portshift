use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{PortShiftError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub general: GeneralConfig,
    pub hotkey: HotkeyConfig,
    pub display: DisplayDdcConfig,
    pub wol: WolConfig,
    /// Per-display port customization keyed by display model or ID (or `"default"`).
    pub displays: BTreeMap<String, DisplayProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub autostart: bool,
    pub show_hud: bool,
    pub show_unused_ports: bool,
    pub onboarding_completed: bool,
    pub local_host_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    /// Symmetric blind-switch shortcut, e.g. `"Control+Alt+S"`.
    pub switch_target: String,
    /// Default target VCP 0x60 code when triggering `switch_target`.
    pub target_input: Option<u16>,
    /// Local host VCP 0x60 code (recorded so peer config export swaps local <-> target cleanly).
    pub local_input: Option<u16>,
    /// Direct per-input shortcuts: VCP code string (e.g. `"15"`) -> shortcut string (e.g. `"Control+Alt+1"`).
    pub direct_hotkeys: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayDdcConfig {
    /// Optional preferred display model or ID.
    pub model: Option<String>,
    /// Delay after I2C write before reading reply (ms). Default 120ms for high-refresh MiniLED monitors.
    pub read_wait_ms: u64,
    /// Number of automatic retries on DDC/CI write/read failure.
    pub retry_count: u32,
    /// Delay between retry attempts (ms).
    pub retry_interval_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WolConfig {
    pub enabled: bool,
    /// Only fire WOL when switching to this specific input code (if `None`, fires for default target).
    pub target_input: Option<u16>,
    pub mac_address: String,
    pub broadcast_addr: String,
    /// Delay in milliseconds between sending WOL packet and issuing DDC switch.
    pub delay_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDirectHotkey {
    /// Display key from `config.displays` (`None` for legacy global `hotkey.direct_hotkeys` or `"default"`).
    pub display_selector: Option<String>,
    pub input_code: u16,
    pub shortcut: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayProfile {
    pub ports: BTreeMap<String, PortCustomization>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PortCustomization {
    pub label: String,
    pub hidden: bool,
    /// Optional direct global shortcut bound to this display's specific input port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
}

impl Default for PortCustomization {
    fn default() -> Self {
        Self {
            label: String::new(),
            hidden: false,
            hotkey: None,
        }
    }
}

impl Default for GeneralConfig {
    fn default() -> Self {
        let local_host_label = if cfg!(target_os = "macos") {
            "Mac".to_string()
        } else if cfg!(target_os = "windows") {
            "Win".to_string()
        } else {
            "Host".to_string()
        };
        Self {
            autostart: false,
            show_hud: true,
            show_unused_ports: false,
            onboarding_completed: false,
            local_host_label,
        }
    }
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            switch_target: "Control+Alt+S".to_string(),
            target_input: None,
            local_input: None,
            direct_hotkeys: BTreeMap::new(),
        }
    }
}

impl Default for DisplayDdcConfig {
    fn default() -> Self {
        Self {
            model: None,
            read_wait_ms: 120,
            retry_count: 3,
            retry_interval_ms: 80,
        }
    }
}

impl Default for WolConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            target_input: None,
            mac_address: String::new(),
            broadcast_addr: "255.255.255.255:9".to_string(),
            delay_ms: 2000,
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            general: GeneralConfig::default(),
            hotkey: HotkeyConfig::default(),
            display: DisplayDdcConfig::default(),
            wol: WolConfig::default(),
            displays: BTreeMap::new(),
        }
    }
}

impl AppConfig {
    /// Returns the platform-standard config file path:
    /// - macOS / Linux: `~/.config/portshift/config.toml`
    /// - Windows: `%APPDATA%\PortShift\config.toml`
    pub fn default_path() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            if let Some(dir) = dirs::config_dir() {
                return dir.join("PortShift").join("config.toml");
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if let Some(home) = dirs::home_dir() {
                return home.join(".config").join("portshift").join("config.toml");
            }
        }
        PathBuf::from("portshift.toml")
    }

    pub fn load_default() -> Result<Self> {
        Self::load_from(&Self::default_path())
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let content = fs::read_to_string(path)
            .map_err(|e| PortShiftError::ConfigIo(format!("读取 {} 失败: {e}", path.display())))?;
        Self::from_toml_str(&content)
    }

    pub fn from_toml_str(content: &str) -> Result<Self> {
        toml::from_str(content).map_err(|e| PortShiftError::ConfigParse(e.to_string()))
    }

    pub fn to_toml_string(&self) -> Result<String> {
        toml::to_string_pretty(self).map_err(|e| PortShiftError::ConfigParse(e.to_string()))
    }

    pub fn save_default(&self) -> Result<PathBuf> {
        let path = Self::default_path();
        self.save_to(&path)?;
        Ok(path)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                PortShiftError::ConfigIo(format!("创建目录 {} 失败: {e}", parent.display()))
            })?;
        }
        let serialized = self.to_toml_string()?;
        fs::write(path, serialized)
            .map_err(|e| PortShiftError::ConfigIo(format!("写入 {} 失败: {e}", path.display())))?;
        Ok(())
    }

    /// Generates a symmetric peer configuration snippet for the opposite computer.
    /// Swaps `local_input` and `target_input` while keeping port aliases, display tuning, and shortcut identical.
    pub fn generate_peer_config(&self) -> Self {
        let mut peer = self.clone();
        peer.hotkey.local_input = self.hotkey.target_input;
        peer.hotkey.target_input = self.hotkey.local_input;
        peer.general.local_host_label = if cfg!(target_os = "macos") {
            "Win".to_string()
        } else {
            "Mac".to_string()
        };
        // WOL is specific to the remote peer's MAC, so disable by default on the exported peer copy.
        peer.wol.enabled = false;
        peer.wol.mac_address.clear();
        peer
    }

    /// Finds the display profile matching either display ID or model name.
    pub fn profile_for(&self, display_id: &str, display_name: &str) -> Option<&DisplayProfile> {
        self.displays
            .get(display_id)
            .or_else(|| self.displays.get(display_name))
            .or_else(|| self.displays.get("default"))
    }

    /// Returns the per-port direct hotkey configured for a specific display, if any.
    /// Falls back to legacy `hotkey.direct_hotkeys` only when `include_legacy` is true.
    pub fn port_hotkey_for(
        &self,
        display_id: &str,
        display_name: &str,
        code: u16,
        include_legacy: bool,
    ) -> Option<String> {
        let code_key = code.to_string();
        if let Some(hk) = self
            .profile_for(display_id, display_name)
            .and_then(|p| p.ports.get(&code_key))
            .and_then(|c| c.hotkey.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(hk.to_string());
        }
        if include_legacy {
            if let Some(hk) = self
                .hotkey
                .direct_hotkeys
                .get(&code_key)
                .map(String::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(hk.to_string());
            }
        }
        None
    }

    /// Collects all direct per-input hotkeys across all configured displays,
    /// followed by legacy top-level `hotkey.direct_hotkeys` entries.
    pub fn collect_direct_hotkeys(&self) -> Vec<ResolvedDirectHotkey> {
        let mut items = Vec::new();

        for (display_key, profile) in &self.displays {
            let selector = if display_key == "default" {
                None
            } else {
                Some(display_key.clone())
            };
            for (code_str, port_cfg) in &profile.ports {
                let Ok(code) = code_str.parse::<u16>() else {
                    continue;
                };
                if let Some(shortcut) = port_cfg
                    .hotkey
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    items.push(ResolvedDirectHotkey {
                        display_selector: selector.clone(),
                        input_code: code,
                        shortcut: shortcut.to_string(),
                    });
                }
            }
        }

        // Legacy fallback entries (target preferred/primary display)
        for (code_str, raw_shortcut) in &self.hotkey.direct_hotkeys {
            let Ok(code) = code_str.parse::<u16>() else {
                continue;
            };
            let trimmed = raw_shortcut.trim();
            if trimmed.is_empty() {
                continue;
            }
            items.push(ResolvedDirectHotkey {
                display_selector: None,
                input_code: code,
                shortcut: trimmed.to_string(),
            });
        }

        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_toml_serialization() {
        let mut cfg = AppConfig::default();
        cfg.hotkey.switch_target = "Control+Alt+S".into();
        cfg.hotkey.local_input = Some(15);
        cfg.hotkey.target_input = Some(16);
        cfg.display.model = Some("P275MV PLUS".into());
        cfg.display.read_wait_ms = 120;
        cfg.display.retry_count = 3;

        let mut profile = DisplayProfile::default();
        profile.ports.insert(
            "15".into(),
            PortCustomization {
                label: "Mac (Type-C 一线通)".into(),
                hidden: false,
                hotkey: Some("Control+Alt+1".into()),
            },
        );
        profile.ports.insert(
            "16".into(),
            PortCustomization {
                label: "Windows PC (DP)".into(),
                hidden: false,
                hotkey: Some("Control+Alt+2".into()),
            },
        );
        cfg.hotkey.direct_hotkeys.insert("15".into(), "Control+Alt+1".into());
        cfg.displays.insert("P275MV PLUS".into(), profile);

        let toml_str = cfg.to_toml_string().unwrap();
        let parsed = AppConfig::from_toml_str(&toml_str).unwrap();
        assert_eq!(parsed.hotkey.target_input, Some(16));
        assert_eq!(parsed.hotkey.local_input, Some(15));
        assert_eq!(parsed.display.model.as_deref(), Some("P275MV PLUS"));
        assert_eq!(
            parsed.hotkey.direct_hotkeys.get("15").map(String::as_str),
            Some("Control+Alt+1")
        );
        assert_eq!(
            parsed.port_hotkey_for("id-1", "P275MV PLUS", 16, false).as_deref(),
            Some("Control+Alt+2")
        );
    }

    #[test]
    fn collects_per_display_and_legacy_direct_hotkeys() {
        let mut cfg = AppConfig::default();

        let mut d1 = DisplayProfile::default();
        d1.ports.insert(
            "15".into(),
            PortCustomization {
                label: "Mac".into(),
                hidden: false,
                hotkey: Some("Control+Alt+1".into()),
            },
        );
        d1.ports.insert(
            "16".into(),
            PortCustomization {
                label: "Win".into(),
                hidden: false,
                hotkey: Some("Control+Alt+2".into()),
            },
        );

        let mut d2 = DisplayProfile::default();
        d2.ports.insert(
            "17".into(),
            PortCustomization {
                label: "PS5".into(),
                hidden: false,
                hotkey: Some("Control+Alt+3".into()),
            },
        );

        cfg.displays.insert("DELL U2723QE".into(), d2);
        cfg.displays.insert("P275MV PLUS".into(), d1);
        cfg.hotkey.direct_hotkeys.insert("18".into(), "Control+Alt+4".into());

        let all = cfg.collect_direct_hotkeys();
        assert_eq!(all.len(), 4);
        assert!(all.contains(&ResolvedDirectHotkey {
            display_selector: Some("P275MV PLUS".into()),
            input_code: 15,
            shortcut: "Control+Alt+1".into(),
        }));
        assert!(all.contains(&ResolvedDirectHotkey {
            display_selector: Some("P275MV PLUS".into()),
            input_code: 16,
            shortcut: "Control+Alt+2".into(),
        }));
        assert!(all.contains(&ResolvedDirectHotkey {
            display_selector: Some("DELL U2723QE".into()),
            input_code: 17,
            shortcut: "Control+Alt+3".into(),
        }));
        assert!(all.contains(&ResolvedDirectHotkey {
            display_selector: None,
            input_code: 18,
            shortcut: "Control+Alt+4".into(),
        }));

        // Legacy fallback only applies when include_legacy = true
        assert_eq!(
            cfg.port_hotkey_for("id-2", "DELL U2723QE", 18, false),
            None
        );
        assert_eq!(
            cfg.port_hotkey_for("id-1", "P275MV PLUS", 18, true).as_deref(),
            Some("Control+Alt+4")
        );
    }

    #[test]
    fn generates_symmetric_peer_config() {
        let mut cfg = AppConfig::default();
        cfg.hotkey.local_input = Some(15);
        cfg.hotkey.target_input = Some(16);
        cfg.wol.enabled = true;
        cfg.wol.mac_address = "A0:AD:9F:C7:0B:17".into();

        let peer = cfg.generate_peer_config();
        assert_eq!(peer.hotkey.local_input, Some(16));
        assert_eq!(peer.hotkey.target_input, Some(15));
        assert!(!peer.wol.enabled);
    }
}

use serde::{Deserialize, Serialize};

/// Standard MCCS VCP feature codes used by PortShift.
pub mod vcp {
    /// Luminance / Brightness (0..=100)
    pub const BRIGHTNESS: u8 = 0x10;
    /// Input Source Select
    pub const INPUT_SELECT: u8 = 0x60;
    /// Audio Speaker Volume (optional/future)
    pub const AUDIO_VOLUME: u8 = 0x62;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VcpValue {
    pub current: u16,
    pub max: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputPort {
    /// Numeric VCP 0x60 value (e.g., 15 for 0x0F, 16 for 0x10).
    pub code: u16,
    /// Hex representation like "0x0F".
    pub hex: String,
    /// User-facing label (custom alias or standard MCCS fallback).
    pub label: String,
    /// Short badge text for UI icon box ("C", "DP", "H1", "H2", etc.).
    pub badge: String,
    /// Whether this port is currently active on the display.
    pub is_current: bool,
    /// Whether this port is hidden in the tray popover.
    pub hidden: bool,
    /// Optional direct hotkey string (e.g., "Control+Alt+1").
    pub hotkey: Option<String>,
    /// Whether this port is the default blind-switch target.
    pub is_default_target: bool,
    /// Whether WOL is enabled when switching to this port.
    pub wol_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayInfo {
    /// Stable identifier (UUID / serial / EDID hash / platform device ID).
    pub id: String,
    /// 1-based index for CLI ergonomics (`portshift switch --display 1 ...`).
    pub index: usize,
    /// Human-readable display model name (e.g., "P275MV PLUS").
    pub name: String,
    /// Manufacturer ID if available (e.g., "KTC", "TIT", "DEL").
    pub manufacturer: Option<String>,
    /// Serial string if available.
    pub serial: Option<String>,
    /// Connection / backend description (e.g., "IOAVService (Apple Silicon)", "Dxva2.dll").
    pub backend: String,
    /// MCCS version parsed from capabilities (e.g., "2.1").
    pub mccs_version: Option<String>,
    /// Raw capabilities string from VCP 0xF3.
    pub raw_capabilities: Option<String>,
    /// Raw 60(...) excerpt from capabilities, e.g., "60(11 12 0F 10)".
    pub input_cap_excerpt: Option<String>,
    /// Current VCP 0x60 input code.
    pub current_input: Option<u16>,
    /// Available input ports discovered from firmware + merged with user config.
    pub inputs: Vec<InputPort>,
    /// Current hardware brightness (0..=100) if readable.
    pub brightness: Option<VcpValue>,
    /// Last round-trip probe latency in milliseconds.
    pub probe_latency_ms: u64,
    /// Whether DDC/CI communication succeeded.
    pub ddc_ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwitchResult {
    pub display_id: String,
    pub display_name: String,
    pub target_code: u16,
    pub target_hex: String,
    pub target_label: String,
    pub attempts: u32,
    pub wol_sent: bool,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeReport {
    pub os: String,
    pub arch: String,
    pub accessibility_granted: bool,
    pub displays: Vec<DisplayInfo>,
    pub ddc_latency_ms: u64,
}

/// Returns standard MCCS fallback name and short badge for a VCP 0x60 input code.
pub fn standard_input_info(code: u16) -> (&'static str, &'static str) {
    match code {
        0x01 => ("VGA 1", "VGA"),
        0x02 => ("VGA 2", "VGA"),
        0x03 => ("DVI 1", "DVI"),
        0x04 => ("DVI 2", "DVI"),
        0x05 => ("Composite 1", "AV1"),
        0x06 => ("Composite 2", "AV2"),
        0x07 => ("S-Video 1", "SV1"),
        0x08 => ("S-Video 2", "SV2"),
        0x09 => ("Tuner 1", "TV1"),
        0x0A => ("Tuner 2", "TV2"),
        0x0B => ("Tuner 3", "TV3"),
        0x0C => ("Component 1", "Y1"),
        0x0D => ("Component 2", "Y2"),
        0x0E => ("Component 3", "Y3"),
        0x0F => ("DisplayPort 1", "DP1"),
        0x10 => ("DisplayPort 2", "DP2"),
        0x11 => ("HDMI 1", "H1"),
        0x12 => ("HDMI 2", "H2"),
        0x13 => ("HDMI 3", "H3"),
        0x14 => ("HDMI 4", "H4"),
        0x1B => ("USB-C", "C"),
        0x1C => ("USB-C 2", "C2"),
        _ => ("输入源", "IN"),
    }
}

/// Infers a clean 1-3 char badge from a user's custom port label (e.g. "Mac (Type-C 一线通)" -> "C").
pub fn infer_badge(label: &str, code: u16) -> String {
    let lower = label.to_lowercase();
    if lower.contains("type-c") || lower.contains("usb-c") || lower.contains("usbc") || lower.contains("thunderbolt") {
        return "C".to_string();
    }
    if lower.contains("dp2") || lower.contains("dp 2") || lower.contains("displayport 2") {
        return "DP2".to_string();
    }
    if lower.contains("dp") || lower.contains("displayport") {
        return "DP".to_string();
    }
    if lower.contains("hdmi 1") || lower.contains("hdmi1") {
        return "H1".to_string();
    }
    if lower.contains("hdmi 2") || lower.contains("hdmi2") {
        return "H2".to_string();
    }
    if lower.contains("hdmi") {
        return "HD".to_string();
    }
    if lower.contains("mac") {
        return "MAC".to_string();
    }
    if lower.contains("win") || lower.contains("pc") {
        return "PC".to_string();
    }
    standard_input_info(code).1.to_string()
}

pub fn format_hex(code: u16) -> String {
    format!("0x{:02X}", code)
}

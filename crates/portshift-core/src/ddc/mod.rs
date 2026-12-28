pub mod mock;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "windows")]
pub mod windows;

use std::thread;
use std::time::{Duration, Instant};

use crate::capabilities::ParsedCapabilities;
use crate::config::{AppConfig, DisplayDdcConfig};
use crate::error::{PortShiftError, Result};
use crate::model::{
    format_hex, infer_badge, standard_input_info, vcp, DisplayInfo, InputPort, ProbeReport,
    SwitchResult, VcpValue,
};
use crate::wol;

/// Raw metadata discovered by a platform DDC backend for a single physical external display.
#[derive(Debug, Clone)]
pub struct RawDisplayDescriptor {
    pub id: String,
    pub index: usize,
    pub name: String,
    pub manufacturer: Option<String>,
    pub serial: Option<String>,
    pub backend: String,
}

/// Low-level platform DDC/CI transport trait.
pub trait DdcBackend: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn list_raw_displays(&self) -> Result<Vec<RawDisplayDescriptor>>;
    fn get_vcp(&self, display_id: &str, vcp_code: u8, read_wait_ms: u64) -> Result<VcpValue>;
    fn set_vcp(&self, display_id: &str, vcp_code: u8, value: u16) -> Result<()>;
    fn get_capabilities(&self, display_id: &str, read_wait_ms: u64) -> Result<String>;
    fn accessibility_granted(&self) -> bool {
        true
    }
}

/// Creates the default platform DDC backend.
pub fn default_backend() -> Box<dyn DdcBackend> {
    if std::env::var("PORTSHIFT_MOCK").ok().as_deref() == Some("1") {
        return Box::new(mock::MockDdcBackend::p275mv_plus());
    }

    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacOsDdcBackend::new())
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsDdcBackend::new())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Box::new(mock::MockDdcBackend::p275mv_plus())
    }
}

/// High-level controller with automatic retries, capabilities parsing, config merging, and WOL integration.
pub struct DdcController {
    backend: Box<dyn DdcBackend>,
}

impl DdcController {
    pub fn new(backend: Box<dyn DdcBackend>) -> Self {
        Self { backend }
    }

    pub fn system() -> Self {
        Self::new(default_backend())
    }

    pub fn backend_name(&self) -> &'static str {
        self.backend.backend_name()
    }

    /// Probes all external displays, reads their capabilities & current input, and merges user config aliases.
    pub fn probe_all(&self, config: &AppConfig) -> Result<ProbeReport> {
        let start_all = Instant::now();
        let raw_displays = self.backend.list_raw_displays()?;
        let mut displays = Vec::with_capacity(raw_displays.len());

        let preferred_model = config
            .display
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);

        for raw in raw_displays {
            let start_one = Instant::now();
            let current_input = self
                .get_vcp_with_retry(&raw.id, vcp::INPUT_SELECT, &config.display)
                .ok()
                .map(|v| v.current);

            let brightness = self
                .get_vcp_with_retry(&raw.id, vcp::BRIGHTNESS, &config.display)
                .ok();

            let raw_caps = self
                .get_capabilities_with_retry(&raw.id, &config.display)
                .ok();

            let parsed_caps = raw_caps.as_deref().map(ParsedCapabilities::parse);
            let resolved_name = parsed_caps
                .as_ref()
                .and_then(|c| c.model.clone())
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| raw.name.clone());

            let ddc_ok = current_input.is_some() || brightness.is_some() || raw_caps.is_some();

            let mut codes = parsed_caps
                .as_ref()
                .map(ParsedCapabilities::input_codes)
                .unwrap_or_default();

            // Always include current_input even if firmware omitted it from capabilities.
            if let Some(cur) = current_input {
                if !codes.contains(&cur) {
                    codes.push(cur);
                    codes.sort_unstable();
                }
            }

            // Include any user-configured ports from profile so manual entries are never lost.
            let profile = config.profile_for(&raw.id, &resolved_name);
            if let Some(prof) = profile {
                for code_str in prof.ports.keys() {
                    if let Ok(code) = code_str.parse::<u16>() {
                        if !codes.contains(&code) {
                            codes.push(code);
                        }
                    }
                }
                codes.sort_unstable();
            }

            let is_primary_display = match preferred_model.as_deref() {
                Some(pref) => {
                    resolved_name.to_ascii_lowercase().contains(pref)
                        || raw.id.to_ascii_lowercase() == pref
                }
                None => displays.is_empty(),
            };

            let inputs: Vec<InputPort> = codes
                .into_iter()
                .map(|code| {
                    let code_key = code.to_string();
                    let custom = profile.and_then(|p| p.ports.get(&code_key));
                    let is_current = current_input == Some(code);
                    let label = custom
                        .map(|c| c.label.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .unwrap_or_else(|| {
                            let (std_name, _) = standard_input_info(code);
                            std_name.to_string()
                        });
                    let hidden = custom.map(|c| c.hidden).unwrap_or(false);
                    let badge = infer_badge(&label, code);
                    let hotkey = config.port_hotkey_for(
                        &raw.id,
                        &resolved_name,
                        code,
                        is_primary_display,
                    );
                    let is_default_target =
                        is_primary_display && config.hotkey.target_input == Some(code);
                    let wol_enabled = config.wol.enabled
                        && is_primary_display
                        && (config.wol.target_input == Some(code)
                            || (config.wol.target_input.is_none() && is_default_target));

                    InputPort {
                        code,
                        hex: format_hex(code),
                        label,
                        badge,
                        is_current,
                        hidden,
                        hotkey,
                        is_default_target,
                        wol_enabled,
                    }
                })
                .collect();

            displays.push(DisplayInfo {
                id: raw.id,
                index: raw.index,
                name: resolved_name,
                manufacturer: raw.manufacturer,
                serial: raw.serial,
                backend: raw.backend,
                mccs_version: parsed_caps.as_ref().and_then(|c| c.mccs_version.clone()),
                input_cap_excerpt: parsed_caps.as_ref().and_then(|c| c.input_excerpt.clone()),
                raw_capabilities: raw_caps,
                current_input,
                inputs,
                brightness,
                probe_latency_ms: start_one.elapsed().as_millis() as u64,
                ddc_ok,
            });
        }

        // If a preferred model was configured but matched no display, ensure the first display
        // still receives legacy primary-target flags as a fallback.
        if !displays.is_empty()
            && preferred_model.is_some()
            && !displays.iter().any(|d| d.inputs.iter().any(|p| p.is_default_target))
        {
            if let Some(first) = displays.first_mut() {
                for port in &mut first.inputs {
                    if port.hotkey.is_none() {
                        port.hotkey = config.port_hotkey_for(&first.id, &first.name, port.code, true);
                    }
                    port.is_default_target = config.hotkey.target_input == Some(port.code);
                    port.wol_enabled = config.wol.enabled
                        && (config.wol.target_input == Some(port.code)
                            || (config.wol.target_input.is_none() && port.is_default_target));
                }
            }
        }

        Ok(ProbeReport {
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            accessibility_granted: self.backend.accessibility_granted(),
            displays,
            ddc_latency_ms: start_all.elapsed().as_millis() as u64,
        })
    }

    /// Resolves a display selector (1-based index, exact ID, or case-insensitive name substring).
    pub fn resolve_display_id(&self, selector: Option<&str>) -> Result<RawDisplayDescriptor> {
        self.resolve_display_with_preferred(selector, None)
    }

    pub fn resolve_display_with_preferred(
        &self,
        selector: Option<&str>,
        preferred_model: Option<&str>,
    ) -> Result<RawDisplayDescriptor> {
        let displays = self.backend.list_raw_displays()?;
        if displays.is_empty() {
            return Err(PortShiftError::NoExternalDisplays);
        }

        let Some(sel) = selector.map(str::trim).filter(|s| !s.is_empty()) else {
            if let Some(pref) = preferred_model.map(str::trim).filter(|s| !s.is_empty()) {
                let pref_lower = pref.to_ascii_lowercase();
                if let Some(found) = displays
                    .iter()
                    .find(|d| d.name.to_ascii_lowercase().contains(&pref_lower))
                {
                    return Ok(found.clone());
                }
            }
            return Ok(displays.into_iter().next().unwrap());
        };

        if let Ok(idx) = sel.parse::<usize>() {
            if let Some(found) = displays.iter().find(|d| d.index == idx) {
                return Ok(found.clone());
            }
        }

        if let Some(found) = displays.iter().find(|d| d.id.eq_ignore_ascii_case(sel)) {
            return Ok(found.clone());
        }

        let sel_lower = sel.to_ascii_lowercase();
        if let Some(found) = displays
            .iter()
            .find(|d| d.name.to_ascii_lowercase().contains(&sel_lower))
        {
            return Ok(found.clone());
        }

        Err(PortShiftError::DisplayNotFound(sel.to_string()))
    }

    /// Resolves a display selector, falling back to VCP 0xF3 capabilities `model(...)`
    /// when OS raw display names (e.g., Windows "Generic PnP Monitor") differ from the
    /// configured firmware model name.
    fn resolve_display_for_ddc(
        &self,
        selector: Option<&str>,
        ddc_cfg: &DisplayDdcConfig,
    ) -> Result<RawDisplayDescriptor> {
        match self.resolve_display_with_preferred(selector, ddc_cfg.model.as_deref()) {
            Ok(disp) => Ok(disp),
            Err(PortShiftError::DisplayNotFound(missing)) => {
                let sel_lower = missing.to_ascii_lowercase();
                let displays = self.backend.list_raw_displays()?;
                for mut disp in displays {
                    if let Ok(raw_caps) = self.get_capabilities_with_retry(&disp.id, ddc_cfg) {
                        let parsed = ParsedCapabilities::parse(&raw_caps);
                        if let Some(model) = parsed.model.filter(|m| !m.is_empty()) {
                            if model.to_ascii_lowercase().contains(&sel_lower) {
                                disp.name = model;
                                return Ok(disp);
                            }
                        }
                    }
                }
                Err(PortShiftError::DisplayNotFound(missing))
            }
            Err(other) => Err(other),
        }
    }

    /// Switches input source on the selected display (optionally triggering WOL first) with automatic retries.
    pub fn switch_input(
        &self,
        display_selector: Option<&str>,
        target_code: u16,
        config: &AppConfig,
        trigger_wol: bool,
    ) -> Result<SwitchResult> {
        let start = Instant::now();
        let display = self.resolve_display_for_ddc(display_selector, &config.display)?;

        let should_wol = trigger_wol
            && config.wol.enabled
            && !config.wol.mac_address.trim().is_empty()
            && (config.wol.target_input == Some(target_code)
                || (config.wol.target_input.is_none()
                    && config.hotkey.target_input == Some(target_code)));

        let mut wol_sent = false;
        if should_wol {
            let broadcast = if config.wol.broadcast_addr.trim().is_empty() {
                None
            } else {
                Some(config.wol.broadcast_addr.as_str())
            };
            if let Err(err) = wol::send_magic_packet(&config.wol.mac_address, broadcast) {
                log::warn!("WOL packet failed before switch: {err}");
            } else {
                wol_sent = true;
                if config.wol.delay_ms > 0 {
                    thread::sleep(Duration::from_millis(config.wol.delay_ms));
                }
            }
        }

        let attempts =
            self.set_vcp_with_retry(&display.id, vcp::INPUT_SELECT, target_code, &config.display)?;

        let target_label = config
            .profile_for(&display.id, &display.name)
            .or_else(|| display_selector.and_then(|sel| config.displays.get(sel)))
            .and_then(|p| p.ports.get(&target_code.to_string()))
            .map(|c| c.label.clone())
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| standard_input_info(target_code).0.to_string());

        Ok(SwitchResult {
            display_id: display.id,
            display_name: display.name,
            target_code,
            target_hex: format_hex(target_code),
            target_label,
            attempts,
            wol_sent,
            elapsed_ms: start.elapsed().as_millis() as u64,
        })
    }

    /// Sets hardware brightness (0..=100) via VCP 0x10.
    pub fn set_brightness(
        &self,
        display_selector: Option<&str>,
        value: u16,
        ddc_cfg: &DisplayDdcConfig,
    ) -> Result<u16> {
        let clamped = value.min(100);
        let display = self.resolve_display_for_ddc(display_selector, ddc_cfg)?;
        self.set_vcp_with_retry(&display.id, vcp::BRIGHTNESS, clamped, ddc_cfg)?;
        Ok(clamped)
    }

    /// Reads hardware brightness via VCP 0x10.
    pub fn get_brightness(
        &self,
        display_selector: Option<&str>,
        ddc_cfg: &DisplayDdcConfig,
    ) -> Result<VcpValue> {
        let display = self.resolve_display_for_ddc(display_selector, ddc_cfg)?;
        self.get_vcp_with_retry(&display.id, vcp::BRIGHTNESS, ddc_cfg)
    }

    /// Reads current VCP 0x60 input code.
    pub fn get_input(
        &self,
        display_selector: Option<&str>,
        ddc_cfg: &DisplayDdcConfig,
    ) -> Result<VcpValue> {
        let display = self.resolve_display_for_ddc(display_selector, ddc_cfg)?;
        self.get_vcp_with_retry(&display.id, vcp::INPUT_SELECT, ddc_cfg)
    }

    pub fn set_vcp_with_retry(
        &self,
        display_id: &str,
        vcp_code: u8,
        value: u16,
        ddc_cfg: &DisplayDdcConfig,
    ) -> Result<u32> {
        let max_attempts = ddc_cfg.retry_count.max(1);
        let mut last_err = None;

        for attempt in 1..=max_attempts {
            match self.backend.set_vcp(display_id, vcp_code, value) {
                Ok(()) => return Ok(attempt),
                Err(err) => {
                    log::warn!(
                        "DDC set_vcp(0x{:02X}={}) attempt {}/{} failed: {}",
                        vcp_code,
                        value,
                        attempt,
                        max_attempts,
                        err
                    );
                    last_err = Some(err);
                    if attempt < max_attempts && ddc_cfg.retry_interval_ms > 0 {
                        thread::sleep(Duration::from_millis(ddc_cfg.retry_interval_ms));
                    }
                }
            }
        }

        Err(last_err.unwrap_or_else(|| PortShiftError::DdcCommunication {
            operation: format!("set VCP 0x{vcp_code:02X}"),
            detail: "未知通信错误".into(),
            attempts: max_attempts,
        }))
    }

    pub fn get_vcp_with_retry(
        &self,
        display_id: &str,
        vcp_code: u8,
        ddc_cfg: &DisplayDdcConfig,
    ) -> Result<VcpValue> {
        let max_attempts = ddc_cfg.retry_count.max(1);
        let mut last_err = None;

        for attempt in 1..=max_attempts {
            match self
                .backend
                .get_vcp(display_id, vcp_code, ddc_cfg.read_wait_ms)
            {
                Ok(val) => return Ok(val),
                Err(err) => {
                    last_err = Some(err);
                    if attempt < max_attempts && ddc_cfg.retry_interval_ms > 0 {
                        thread::sleep(Duration::from_millis(ddc_cfg.retry_interval_ms));
                    }
                }
            }
        }

        Err(last_err.unwrap_or_else(|| PortShiftError::DdcCommunication {
            operation: format!("get VCP 0x{vcp_code:02X}"),
            detail: "读取超时".into(),
            attempts: max_attempts,
        }))
    }

    pub fn get_capabilities_with_retry(
        &self,
        display_id: &str,
        ddc_cfg: &DisplayDdcConfig,
    ) -> Result<String> {
        let max_attempts = ddc_cfg.retry_count.max(1).min(2);
        let mut last_err = None;

        for attempt in 1..=max_attempts {
            match self
                .backend
                .get_capabilities(display_id, ddc_cfg.read_wait_ms)
            {
                Ok(caps) if !caps.trim().is_empty() => return Ok(caps),
                Ok(_) => {
                    last_err = Some(PortShiftError::CapabilitiesParse(
                        "显示器返回了空的 Capabilities 字符串".into(),
                    ));
                }
                Err(err) => last_err = Some(err),
            }
            if attempt < max_attempts && ddc_cfg.retry_interval_ms > 0 {
                thread::sleep(Duration::from_millis(ddc_cfg.retry_interval_ms));
            }
        }

        Err(last_err.unwrap_or_else(|| {
            PortShiftError::CapabilitiesParse("无法读取显示器 Capabilities".into())
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DisplayProfile, PortCustomization};
    use crate::ddc::mock::MockDdcBackend;

    #[test]
    fn probes_and_switches_on_mock_p275mv_plus() {
        let ctrl = DdcController::new(Box::new(MockDdcBackend::p275mv_plus()));
        let mut cfg = AppConfig::default();
        cfg.display.retry_interval_ms = 0;
        cfg.hotkey.local_input = Some(15);
        cfg.hotkey.target_input = Some(16);

        let mut prof = DisplayProfile::default();
        prof.ports.insert(
            "15".into(),
            PortCustomization {
                label: "Mac (Type-C 一线通)".into(),
                hidden: false,
                hotkey: None,
            },
        );
        prof.ports.insert(
            "16".into(),
            PortCustomization {
                label: "Windows PC (DP)".into(),
                hidden: false,
                hotkey: None,
            },
        );
        cfg.displays.insert("P275MV PLUS".into(), prof);

        let report = ctrl.probe_all(&cfg).unwrap();
        assert_eq!(report.displays.len(), 1);
        let disp = &report.displays[0];
        assert_eq!(disp.name, "P275MV PLUS");
        assert_eq!(disp.current_input, Some(15));
        assert_eq!(disp.inputs.len(), 4);
        assert!(disp.inputs[0].is_current);
        assert_eq!(disp.inputs[0].label, "Mac (Type-C 一线通)");
        assert!(disp.inputs[1].is_default_target);

        let sw = ctrl.switch_input(Some("1"), 16, &cfg, false).unwrap();
        assert_eq!(sw.target_code, 16);
        assert_eq!(sw.target_hex, "0x10");
        assert_eq!(sw.target_label, "Windows PC (DP)");

        let after = ctrl.get_input(Some("1"), &cfg.display).unwrap();
        assert_eq!(after.current, 16);

        ctrl.set_brightness(Some("1"), 72, &cfg.display).unwrap();
        let b = ctrl.get_brightness(Some("1"), &cfg.display).unwrap();
        assert_eq!(b.current, 72);
    }

    #[test]
    fn retries_transient_write_failures() {
        let mock = MockDdcBackend::p275mv_plus_with_flaky_writes(2);
        let ctrl = DdcController::new(Box::new(mock));
        let mut cfg = AppConfig::default();
        cfg.display.retry_count = 3;
        cfg.display.retry_interval_ms = 0;

        let res = ctrl.switch_input(None, 16, &cfg, false).unwrap();
        assert_eq!(res.attempts, 3);
    }

    #[test]
    fn probes_and_switches_multiple_displays_independently() {
        let ctrl = DdcController::new(Box::new(MockDdcBackend::dual_displays()));
        let mut cfg = AppConfig::default();
        cfg.display.retry_interval_ms = 0;
        cfg.display.model = Some("P275MV PLUS".into());
        cfg.hotkey.target_input = Some(16);

        let mut p1 = DisplayProfile::default();
        p1.ports.insert(
            "15".into(),
            PortCustomization {
                label: "Mac M4".into(),
                hidden: false,
                hotkey: Some("Control+Alt+1".into()),
            },
        );
        cfg.displays.insert("P275MV PLUS".into(), p1);

        let mut p2 = DisplayProfile::default();
        p2.ports.insert(
            "17".into(),
            PortCustomization {
                label: "PS5 HDMI".into(),
                hidden: false,
                hotkey: Some("Control+Alt+3".into()),
            },
        );
        cfg.displays.insert("DELL U2723QE".into(), p2);

        let report = ctrl.probe_all(&cfg).unwrap();
        assert_eq!(report.displays.len(), 2);

        // Display 1 gets its own hotkey on port 15, not Display 2's
        let d1 = &report.displays[0];
        assert_eq!(d1.name, "P275MV PLUS");
        assert_eq!(
            d1.inputs.iter().find(|p| p.code == 15).and_then(|p| p.hotkey.as_deref()),
            Some("Control+Alt+1")
        );
        assert_eq!(
            d1.inputs.iter().find(|p| p.code == 17).and_then(|p| p.hotkey.as_deref()),
            None
        );

        // Display 2 resolves model from capabilities and gets its own hotkey on port 17
        let d2 = &report.displays[1];
        assert_eq!(d2.name, "DELL U2723QE");
        assert_eq!(
            d2.inputs.iter().find(|p| p.code == 17).and_then(|p| p.hotkey.as_deref()),
            Some("Control+Alt+3")
        );
        assert_eq!(
            d2.inputs.iter().find(|p| p.code == 15).and_then(|p| p.hotkey.as_deref()),
            None
        );

        // Switching Display 2 by its capabilities model name works even though raw OS name is "Generic PnP Monitor"
        let sw2 = ctrl
            .switch_input(Some("DELL U2723QE"), 17, &cfg, false)
            .unwrap();
        assert_eq!(sw2.display_id, "99AA11BB-DELL-U2723QE");
        assert_eq!(sw2.display_name, "DELL U2723QE");
        assert_eq!(sw2.target_code, 17);
        assert_eq!(sw2.target_label, "PS5 HDMI");

        // Display 1 remains untouched at input 15, Display 2 moved to 17
        assert_eq!(ctrl.get_input(Some("1"), &cfg.display).unwrap().current, 15);
        assert_eq!(ctrl.get_input(Some("2"), &cfg.display).unwrap().current, 17);
    }
}

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use crate::ddc::{DdcBackend, RawDisplayDescriptor};
use crate::error::{PortShiftError, Result};
use crate::model::{vcp, VcpValue};

struct MockDisplayState {
    descriptor: RawDisplayDescriptor,
    capabilities: String,
    current_input: Mutex<u16>,
    brightness: Mutex<u16>,
}

/// Deterministic in-memory mock backend modeled after real DDC/CI monitors.
pub struct MockDdcBackend {
    displays: Vec<MockDisplayState>,
    fail_writes_remaining: AtomicU32,
}

impl MockDdcBackend {
    pub fn p275mv_plus() -> Self {
        Self::p275mv_plus_with_flaky_writes(0)
    }

    pub fn p275mv_plus_with_flaky_writes(transient_failures: u32) -> Self {
        Self {
            displays: vec![MockDisplayState {
                descriptor: RawDisplayDescriptor {
                    id: "3EB55E52-P275MV-PLUS".to_string(),
                    index: 1,
                    name: "P275MV PLUS".to_string(),
                    manufacturer: Some("KTC".to_string()),
                    serial: Some("0000000000000".to_string()),
                    backend: "Mock DDC/CI (P275MV PLUS)".to_string(),
                },
                capabilities: "(prot(monitor)type(lcd)model(P275MV PLUS)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(05 06 08 0B) 60(11 12 0F 10) 62 8D AC AE B2 B6 C6 C8 CA CC(01 02 0D) D6(01 04 05) DF)mswhql(1)asset_eep(40)mccs_ver(2.1))".to_string(),
                current_input: Mutex::new(15),
                brightness: Mutex::new(45),
            }],
            fail_writes_remaining: AtomicU32::new(transient_failures),
        }
    }

    /// Dual-monitor mock backend for multi-display testing (including a display whose raw OS name differs from its capabilities model).
    pub fn dual_displays() -> Self {
        Self {
            displays: vec![
                MockDisplayState {
                    descriptor: RawDisplayDescriptor {
                        id: "3EB55E52-P275MV-PLUS".to_string(),
                        index: 1,
                        name: "P275MV PLUS".to_string(),
                        manufacturer: Some("KTC".to_string()),
                        serial: Some("SN-001".to_string()),
                        backend: "Mock DDC/CI".to_string(),
                    },
                    capabilities: "(prot(monitor)type(lcd)model(P275MV PLUS)vcp(10 60(0F 10 11 12))mccs_ver(2.1))".to_string(),
                    current_input: Mutex::new(15),
                    brightness: Mutex::new(45),
                },
                MockDisplayState {
                    descriptor: RawDisplayDescriptor {
                        id: "99AA11BB-DELL-U2723QE".to_string(),
                        index: 2,
                        name: "Generic PnP Monitor".to_string(),
                        manufacturer: Some("DEL".to_string()),
                        serial: Some("SN-002".to_string()),
                        backend: "Mock DDC/CI".to_string(),
                    },
                    capabilities: "(prot(monitor)type(lcd)model(DELL U2723QE)vcp(10 60(0F 11 1B))mccs_ver(2.1))".to_string(),
                    current_input: Mutex::new(27),
                    brightness: Mutex::new(60),
                },
            ],
            fail_writes_remaining: AtomicU32::new(0),
        }
    }

    fn find_display(&self, display_id: &str) -> Result<&MockDisplayState> {
        self.displays
            .iter()
            .find(|d| d.descriptor.id == display_id)
            .ok_or_else(|| PortShiftError::DisplayNotFound(display_id.to_string()))
    }
}

impl DdcBackend for MockDdcBackend {
    fn backend_name(&self) -> &'static str {
        "Mock DDC/CI"
    }

    fn list_raw_displays(&self) -> Result<Vec<RawDisplayDescriptor>> {
        Ok(self.displays.iter().map(|d| d.descriptor.clone()).collect())
    }

    fn get_vcp(&self, display_id: &str, vcp_code: u8, _read_wait_ms: u64) -> Result<VcpValue> {
        let disp = self.find_display(display_id)?;
        match vcp_code {
            vcp::INPUT_SELECT => Ok(VcpValue {
                current: *disp.current_input.lock().unwrap(),
                max: 0x1B,
            }),
            vcp::BRIGHTNESS => Ok(VcpValue {
                current: *disp.brightness.lock().unwrap(),
                max: 100,
            }),
            other => Err(PortShiftError::UnsupportedVcp(other)),
        }
    }

    fn set_vcp(&self, display_id: &str, vcp_code: u8, value: u16) -> Result<()> {
        let disp = self.find_display(display_id)?;
        let mut should_fail = false;
        loop {
            let cur = self.fail_writes_remaining.load(Ordering::SeqCst);
            if cur == 0 {
                break;
            }
            if self
                .fail_writes_remaining
                .compare_exchange(cur, cur - 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                should_fail = true;
                break;
            }
        }
        if should_fail {
            return Err(PortShiftError::DdcCommunication {
                operation: format!("set VCP 0x{vcp_code:02X}"),
                detail: "Simulated transient I2C NACK".into(),
                attempts: 1,
            });
        }

        match vcp_code {
            vcp::INPUT_SELECT => {
                *disp.current_input.lock().unwrap() = value;
                Ok(())
            }
            vcp::BRIGHTNESS => {
                *disp.brightness.lock().unwrap() = value.min(100);
                Ok(())
            }
            other => Err(PortShiftError::UnsupportedVcp(other)),
        }
    }

    fn get_capabilities(&self, display_id: &str, _read_wait_ms: u64) -> Result<String> {
        let disp = self.find_display(display_id)?;
        Ok(disp.capabilities.clone())
    }
}

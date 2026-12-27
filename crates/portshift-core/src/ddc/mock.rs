use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use crate::ddc::{DdcBackend, RawDisplayDescriptor};
use crate::error::{PortShiftError, Result};
use crate::model::{vcp, VcpValue};

/// Deterministic in-memory mock backend modeled after a real Titan Army P275MV PLUS.
pub struct MockDdcBackend {
    display: RawDisplayDescriptor,
    capabilities: String,
    current_input: Mutex<u16>,
    brightness: Mutex<u16>,
    fail_writes_remaining: AtomicU32,
}

impl MockDdcBackend {
    pub fn p275mv_plus() -> Self {
        Self::p275mv_plus_with_flaky_writes(0)
    }

    pub fn p275mv_plus_with_flaky_writes(transient_failures: u32) -> Self {
        Self {
            display: RawDisplayDescriptor {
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
            fail_writes_remaining: AtomicU32::new(transient_failures),
        }
    }
}

impl DdcBackend for MockDdcBackend {
    fn backend_name(&self) -> &'static str {
        "Mock DDC/CI"
    }

    fn list_raw_displays(&self) -> Result<Vec<RawDisplayDescriptor>> {
        Ok(vec![self.display.clone()])
    }

    fn get_vcp(&self, display_id: &str, vcp_code: u8, _read_wait_ms: u64) -> Result<VcpValue> {
        if display_id != self.display.id {
            return Err(PortShiftError::DisplayNotFound(display_id.to_string()));
        }
        match vcp_code {
            vcp::INPUT_SELECT => Ok(VcpValue {
                current: *self.current_input.lock().unwrap(),
                max: 0x12,
            }),
            vcp::BRIGHTNESS => Ok(VcpValue {
                current: *self.brightness.lock().unwrap(),
                max: 100,
            }),
            other => Err(PortShiftError::UnsupportedVcp(other)),
        }
    }

    fn set_vcp(&self, display_id: &str, vcp_code: u8, value: u16) -> Result<()> {
        if display_id != self.display.id {
            return Err(PortShiftError::DisplayNotFound(display_id.to_string()));
        }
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
                *self.current_input.lock().unwrap() = value;
                Ok(())
            }
            vcp::BRIGHTNESS => {
                *self.brightness.lock().unwrap() = value.min(100);
                Ok(())
            }
            other => Err(PortShiftError::UnsupportedVcp(other)),
        }
    }

    fn get_capabilities(&self, display_id: &str, _read_wait_ms: u64) -> Result<String> {
        if display_id != self.display.id {
            return Err(PortShiftError::DisplayNotFound(display_id.to_string()));
        }
        Ok(self.capabilities.clone())
    }
}

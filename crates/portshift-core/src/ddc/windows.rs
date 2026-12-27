#![cfg(target_os = "windows")]

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::ptr;

use windows_sys::Win32::Devices::Display::{
    CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitors, GetCapabilitiesStringLength,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, SetVCPFeature, MC_VCP_CODE_TYPE, PHYSICAL_MONITOR,
};
use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, DISPLAY_DEVICEW, HDC, HMONITOR,
    MONITORINFOEXW,
};

use crate::ddc::{DdcBackend, RawDisplayDescriptor};
use crate::error::{PortShiftError, Result};
use crate::model::VcpValue;

struct PhysicalMonitorGroup {
    monitors: Vec<PHYSICAL_MONITOR>,
}

impl Drop for PhysicalMonitorGroup {
    fn drop(&mut self) {
        if !self.monitors.is_empty() {
            unsafe {
                DestroyPhysicalMonitors(self.monitors.len() as u32, self.monitors.as_ptr());
            }
        }
    }
}

struct EnumeratedMonitor {
    hmonitor: HMONITOR,
    device_name: String,
    friendly_name: String,
}

unsafe extern "system" fn enum_monitor_cb(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam as *mut Vec<EnumeratedMonitor>);

    let mut info: MONITORINFOEXW = std::mem::zeroed();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut _) != 0 {
        let device_name = utf16_z_to_string(&info.szDevice);
        let friendly_name = query_friendly_monitor_name(&info.szDevice)
            .unwrap_or_else(|| device_name.clone());

        list.push(EnumeratedMonitor {
            hmonitor,
            device_name,
            friendly_name,
        });
    }
    1
}

fn utf16_z_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..len])
        .to_string_lossy()
        .trim()
        .to_string()
}

fn query_friendly_monitor_name(device_name_w: &[u16]) -> Option<String> {
    unsafe {
        let mut dev: DISPLAY_DEVICEW = std::mem::zeroed();
        dev.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if EnumDisplayDevicesW(device_name_w.as_ptr(), 0, &mut dev, 0) != 0 {
            let s = utf16_z_to_string(&dev.DeviceString);
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn enumerate_hmonitors() -> Vec<EnumeratedMonitor> {
    let mut list: Vec<EnumeratedMonitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(enum_monitor_cb),
            (&mut list as *mut Vec<EnumeratedMonitor>) as LPARAM,
        );
    }
    list
}

fn open_physical_monitors(hmonitor: HMONITOR) -> Result<PhysicalMonitorGroup> {
    let mut count: u32 = 0;
    let ok = unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmonitor, &mut count) };
    if ok == 0 || count == 0 {
        return Err(PortShiftError::DdcCommunication {
            operation: "GetNumberOfPhysicalMonitorsFromHMONITOR".into(),
            detail: "无法获取物理显示器句柄".into(),
            attempts: 1,
        });
    }

    let mut monitors: Vec<PHYSICAL_MONITOR> = vec![unsafe { std::mem::zeroed() }; count as usize];
    let ok = unsafe { GetPhysicalMonitorsFromHMONITOR(hmonitor, count, monitors.as_mut_ptr()) };
    if ok == 0 {
        return Err(PortShiftError::DdcCommunication {
            operation: "GetPhysicalMonitorsFromHMONITOR".into(),
            detail: "Dxva2 打开物理显示器失败".into(),
            attempts: 1,
        });
    }

    Ok(PhysicalMonitorGroup { monitors })
}

pub struct WindowsDdcBackend;

impl WindowsDdcBackend {
    pub fn new() -> Self {
        Self
    }

    fn with_physical_handle<T, F>(&self, display_id: &str, f: F) -> Result<T>
    where
        F: FnOnce(windows_sys::Win32::Foundation::HANDLE) -> Result<T>,
    {
        let hmonitors = enumerate_hmonitors();
        for mon in hmonitors {
            let group = match open_physical_monitors(mon.hmonitor) {
                Ok(g) => g,
                Err(_) => continue,
            };
            for (sub_idx, pm) in group.monitors.iter().enumerate() {
                let candidate_id = format!("{}#{}", mon.device_name, sub_idx);
                if candidate_id == display_id {
                    return f(pm.hPhysicalMonitor);
                }
            }
        }
        Err(PortShiftError::DisplayNotFound(display_id.to_string()))
    }
}

impl DdcBackend for WindowsDdcBackend {
    fn backend_name(&self) -> &'static str {
        "Dxva2.dll (Win32)"
    }

    fn list_raw_displays(&self) -> Result<Vec<RawDisplayDescriptor>> {
        let hmonitors = enumerate_hmonitors();
        let mut results = Vec::new();

        for mon in hmonitors {
            let Ok(group) = open_physical_monitors(mon.hmonitor) else {
                continue;
            };
            for (sub_idx, pm) in group.monitors.iter().enumerate() {
                let desc_buf = pm.szPhysicalMonitorDescription;
                let desc = utf16_z_to_string(&desc_buf);
                let name = if !desc.is_empty() && !desc.eq_ignore_ascii_case("Generic PnP Monitor")
                {
                    desc
                } else {
                    mon.friendly_name.clone()
                };

                let index = results.len() + 1;
                results.push(RawDisplayDescriptor {
                    id: format!("{}#{}", mon.device_name, sub_idx),
                    index,
                    name,
                    manufacturer: None,
                    serial: None,
                    backend: "Dxva2.dll (Win32)".to_string(),
                });
            }
        }

        Ok(results)
    }

    fn get_vcp(&self, display_id: &str, vcp_code: u8, _read_wait_ms: u64) -> Result<VcpValue> {
        self.with_physical_handle(display_id, |handle| {
            let mut vcp_type: MC_VCP_CODE_TYPE = 0;
            let mut current: u32 = 0;
            let mut max: u32 = 0;

            let ok = unsafe {
                GetVCPFeatureAndVCPFeatureReply(
                    handle,
                    vcp_code,
                    &mut vcp_type,
                    &mut current,
                    &mut max,
                )
            };

            if ok == 0 {
                return Err(PortShiftError::DdcCommunication {
                    operation: format!("GetVCPFeatureAndVCPFeatureReply(0x{vcp_code:02X})"),
                    detail: "Dxva2 读取 VCP 失败，请确认显示器已开启 DDC/CI".into(),
                    attempts: 1,
                });
            }

            Ok(VcpValue {
                current: (current & 0xFFFF) as u16,
                max: (max & 0xFFFF) as u16,
            })
        })
    }

    fn set_vcp(&self, display_id: &str, vcp_code: u8, value: u16) -> Result<()> {
        self.with_physical_handle(display_id, |handle| {
            let ok = unsafe { SetVCPFeature(handle, vcp_code, value as u32) };
            if ok == 0 {
                return Err(PortShiftError::DdcCommunication {
                    operation: format!("SetVCPFeature(0x{vcp_code:02X}={value})"),
                    detail: "Dxva2 写入 VCP 失败".into(),
                    attempts: 1,
                });
            }
            Ok(())
        })
    }

    fn get_capabilities(&self, display_id: &str, _read_wait_ms: u64) -> Result<String> {
        self.with_physical_handle(display_id, |handle| {
            let mut len: u32 = 0;
            let ok = unsafe { GetCapabilitiesStringLength(handle, &mut len) };
            if ok == 0 || len == 0 {
                return Err(PortShiftError::CapabilitiesParse(
                    "GetCapabilitiesStringLength 失败".into(),
                ));
            }

            let mut buf = vec![0u8; len as usize];
            let ok = unsafe {
                CapabilitiesRequestAndCapabilitiesReply(handle, buf.as_mut_ptr(), len)
            };
            if ok == 0 {
                return Err(PortShiftError::CapabilitiesParse(
                    "CapabilitiesRequestAndCapabilitiesReply 失败".into(),
                ));
            }

            let cleaned: String = buf
                .into_iter()
                .take_while(|&b| b != 0)
                .filter(|&b| b == b'\t' || (0x20..=0x7E).contains(&b))
                .map(char::from)
                .collect();
            Ok(cleaned)
        })
    }
}

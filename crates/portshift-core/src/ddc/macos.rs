#![cfg(target_os = "macos")]

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr};
use std::thread;
use std::time::Duration;

use core_foundation::base::{kCFAllocatorDefault, CFAllocatorRef, CFRelease, CFTypeRef, TCFType};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef, CFMutableDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};

use crate::ddc::{DdcBackend, RawDisplayDescriptor};
use crate::error::{PortShiftError, Result};
use crate::model::VcpValue;

type MachPort = u32;
type IoObject = u32;
type IoIterator = u32;
type IoService = u32;
type IoRegistryEntry = u32;
type KernReturn = i32;
type IoReturn = i32;

const KERN_SUCCESS: KernReturn = 0;
const DDC_CHIP_ADDR: u32 = 0x37;
const DDC_WRITE_DATA_ADDR: u32 = 0x51;
const DDC_READ_DATA_ADDR: u32 = 0x00;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> CFMutableDictionaryRef;
    fn IOServiceGetMatchingServices(
        main_port: MachPort,
        matching: CFDictionaryRef,
        existing: *mut IoIterator,
    ) -> KernReturn;
    fn IOIteratorNext(iterator: IoIterator) -> IoObject;
    fn IOObjectRelease(object: IoObject) -> KernReturn;
    fn IORegistryEntryCreateCFProperty(
        entry: IoRegistryEntry,
        key: CFStringRef,
        allocator: CFAllocatorRef,
        options: u32,
    ) -> CFTypeRef;
    fn IORegistryEntryGetPath(
        entry: IoRegistryEntry,
        plane: *const c_char,
        path: *mut c_char,
    ) -> KernReturn;
    fn IORegistryEntryGetRegistryEntryID(entry: IoRegistryEntry, entry_id: *mut u64) -> KernReturn;

    // Apple Silicon private IOAVService I2C symbols
    fn IOAVServiceCreateWithService(allocator: CFAllocatorRef, service: IoService) -> CFTypeRef;
    fn IOAVServiceReadI2C(
        service: CFTypeRef,
        chip_address: u32,
        data_address: u32,
        output_buffer: *mut u8,
        output_buffer_size: u32,
    ) -> IoReturn;
    fn IOAVServiceWriteI2C(
        service: CFTypeRef,
        chip_address: u32,
        data_address: u32,
        input_buffer: *const u8,
        input_buffer_size: u32,
    ) -> IoReturn;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

/// RAII wrapper for an Apple Silicon `IOAVServiceRef`.
struct AvServiceHandle {
    raw: CFTypeRef,
}

impl AvServiceHandle {
    fn from_io_service(service: IoService) -> Option<Self> {
        let raw = unsafe { IOAVServiceCreateWithService(kCFAllocatorDefault, service) };
        if raw.is_null() {
            None
        } else {
            Some(Self { raw })
        }
    }

    fn write_i2c(&self, payload: &[u8]) -> std::result::Result<(), IoReturn> {
        let ret = unsafe {
            IOAVServiceWriteI2C(
                self.raw,
                DDC_CHIP_ADDR,
                DDC_WRITE_DATA_ADDR,
                payload.as_ptr(),
                payload.len() as u32,
            )
        };
        if ret == KERN_SUCCESS {
            Ok(())
        } else {
            Err(ret)
        }
    }

    fn read_i2c(&self, buf: &mut [u8]) -> std::result::Result<(), IoReturn> {
        let ret = unsafe {
            IOAVServiceReadI2C(
                self.raw,
                DDC_CHIP_ADDR,
                DDC_READ_DATA_ADDR,
                buf.as_mut_ptr(),
                buf.len() as u32,
            )
        };
        if ret == KERN_SUCCESS {
            Ok(())
        } else {
            Err(ret)
        }
    }
}

impl Drop for AvServiceHandle {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { CFRelease(self.raw) };
        }
    }
}

#[derive(Debug, Clone)]
struct FramebufferAttrs {
    product_name: Option<String>,
    manufacturer: Option<String>,
    serial: Option<String>,
}

struct DiscoveredMacDisplay {
    descriptor: RawDisplayDescriptor,
    registry_entry_id: u64,
    has_attrs: bool,
}

pub struct MacOsDdcBackend;

impl MacOsDdcBackend {
    pub fn new() -> Self {
        Self
    }

    /// Collects `DisplayAttributes` from all `IOMobileFramebufferShim` / `AppleCLCD2` nodes,
    /// keyed by Apple Silicon display pipeline suffix (e.g. `dispext0@` -> `"ext0"`, `disp0@` -> `"0"`).
    fn collect_framebuffer_attributes() -> HashMap<String, FramebufferAttrs> {
        let mut map = HashMap::new();

        for class in [b"IOMobileFramebufferShim\0".as_slice(), b"AppleCLCD2\0".as_slice()] {
            let class_cstr = CStr::from_bytes_with_nul(class).unwrap();
            let matching = unsafe { IOServiceMatching(class_cstr.as_ptr()) };
            if matching.is_null() {
                continue;
            }
            let mut iter: IoIterator = 0;
            let kr = unsafe { IOServiceGetMatchingServices(0, matching as CFDictionaryRef, &mut iter) };
            if kr != KERN_SUCCESS {
                continue;
            }

            loop {
                let entry = unsafe { IOIteratorNext(iter) };
                if entry == 0 {
                    break;
                }

                if let (Some(path), Some((product_name, manufacturer, serial))) = (
                    get_io_service_path(entry),
                    read_display_attributes(entry),
                ) {
                    if let Some(pipe_key) = extract_pipeline_key(&path) {
                        map.entry(pipe_key).or_insert(FramebufferAttrs {
                            product_name,
                            manufacturer,
                            serial,
                        });
                    }
                }

                unsafe { IOObjectRelease(entry) };
            }

            unsafe { IOObjectRelease(iter) };
        }

        map
    }

    fn enumerate_external_services() -> Result<Vec<(DiscoveredMacDisplay, IoService)>> {
        let fb_attrs = Self::collect_framebuffer_attributes();

        let class_name = CStr::from_bytes_with_nul(b"DCPAVServiceProxy\0").unwrap();
        let matching = unsafe { IOServiceMatching(class_name.as_ptr()) };
        if matching.is_null() {
            return Err(PortShiftError::DdcCommunication {
                operation: "IOServiceMatching(DCPAVServiceProxy)".into(),
                detail: "无法创建 IOKit 匹配字典".into(),
                attempts: 1,
            });
        }

        let mut iter: IoIterator = 0;
        let kr = unsafe { IOServiceGetMatchingServices(0, matching as CFDictionaryRef, &mut iter) };
        if kr != KERN_SUCCESS {
            return Err(PortShiftError::DdcCommunication {
                operation: "IOServiceGetMatchingServices".into(),
                detail: format!("IOKit 返回错误码 0x{kr:08X}"),
                attempts: 1,
            });
        }

        let mut results: Vec<(DiscoveredMacDisplay, IoService)> = Vec::new();

        loop {
            let service = unsafe { IOIteratorNext(iter) };
            if service == 0 {
                break;
            }

            // Skip built-in / embedded displays ("Location" == "Embedded")
            if let Some(loc) = get_cf_string_property(service, "Location") {
                if loc.eq_ignore_ascii_case("Embedded") {
                    unsafe { IOObjectRelease(service) };
                    continue;
                }
            }

            // Verify an IOAVService handle can actually be opened for this proxy node.
            if AvServiceHandle::from_io_service(service).is_none() {
                unsafe { IOObjectRelease(service) };
                continue;
            }

            let mut entry_id: u64 = 0;
            unsafe { IORegistryEntryGetRegistryEntryID(service, &mut entry_id) };

            let path = get_io_service_path(service);
            let pipe_key = path.as_deref().and_then(extract_pipeline_key);
            let attrs = pipe_key.as_ref().and_then(|k| fb_attrs.get(k));

            let name = attrs
                .and_then(|a| a.product_name.clone())
                .unwrap_or_else(|| format!("External Display #{}", results.len() + 1));
            let manufacturer = attrs.and_then(|a| a.manufacturer.clone());
            let serial = attrs.and_then(|a| a.serial.clone());

            let stable_id = format!("IOAV-{entry_id:X}");
            let has_attrs = attrs.is_some();

            let descriptor = RawDisplayDescriptor {
                id: stable_id,
                index: 0, // Assigned after filtering/sorting
                name,
                manufacturer,
                serial,
                backend: "IOAVService (Apple Silicon)".to_string(),
            };

            results.push((
                DiscoveredMacDisplay {
                    descriptor,
                    registry_entry_id: entry_id,
                    has_attrs,
                },
                service,
            ));
        }

        unsafe { IOObjectRelease(iter) };

        // If at least one proxy matched a real IOMobileFramebufferShim DisplayAttributes node,
        // drop unattached placeholder DCPAVServiceProxy nodes (common on Mac mini / Studio).
        let any_with_attrs = results.iter().any(|(d, _)| d.has_attrs);
        if any_with_attrs {
            let mut filtered = Vec::with_capacity(results.len());
            for (disc, svc) in results {
                if disc.has_attrs {
                    filtered.push((disc, svc));
                } else {
                    unsafe { IOObjectRelease(svc) };
                }
            }
            results = filtered;
        }

        for (idx, (disc, _)) in results.iter_mut().enumerate() {
            disc.descriptor.index = idx + 1;
        }

        Ok(results)
    }

    fn open_av_service_by_id(&self, display_id: &str) -> Result<AvServiceHandle> {
        let services = Self::enumerate_external_services()?;
        let mut target_handle = None;

        for (disc, service) in services {
            if disc.descriptor.id == display_id
                || format!("IOAV-{:X}", disc.registry_entry_id) == display_id
            {
                target_handle = AvServiceHandle::from_io_service(service);
            }
            unsafe { IOObjectRelease(service) };
        }

        target_handle.ok_or_else(|| PortShiftError::DisplayNotFound(display_id.to_string()))
    }
}

/// Extracts the shared display pipeline identifier from an Apple Silicon IOService path:
/// - `.../dispext0@84000000/...` -> `Some("ext0")`
/// - `.../dcpext0@86E00000/...`  -> `Some("ext0")`
/// - `.../disp0@A000000/...`     -> `Some("0")`
/// - `.../dcp0@8A00000/...`      -> `Some("0")`
fn extract_pipeline_key(io_path: &str) -> Option<String> {
    for segment in io_path.split('/') {
        let base = segment.split('@').next().unwrap_or(segment);
        if let Some(rest) = base.strip_prefix("dispext") {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return Some(format!("ext{rest}"));
            }
        }
        if let Some(rest) = base.strip_prefix("dcpext") {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return Some(format!("ext{rest}"));
            }
        }
        if let Some(rest) = base.strip_prefix("disp") {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return Some(rest.to_string());
            }
        }
        if let Some(rest) = base.strip_prefix("dcp") {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return Some(rest.to_string());
            }
        }
    }
    None
}

fn get_io_service_path(entry: IoRegistryEntry) -> Option<String> {
    let plane = CStr::from_bytes_with_nul(b"IOService\0").unwrap();
    let mut buf = [0u8; 1024];
    let kr = unsafe {
        IORegistryEntryGetPath(entry, plane.as_ptr(), buf.as_mut_ptr() as *mut c_char)
    };
    if kr != KERN_SUCCESS {
        return None;
    }
    let nul_pos = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8(buf[..nul_pos].to_vec()).ok()
}

fn ddc_write_checksum(payload_without_chk: &[u8]) -> u8 {
    let mut chk: u8 = ((DDC_CHIP_ADDR as u8) << 1) ^ (DDC_WRITE_DATA_ADDR as u8);
    for &b in payload_without_chk {
        chk ^= b;
    }
    chk
}

impl DdcBackend for MacOsDdcBackend {
    fn backend_name(&self) -> &'static str {
        "IOAVService (Apple Silicon)"
    }

    fn accessibility_granted(&self) -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    fn list_raw_displays(&self) -> Result<Vec<RawDisplayDescriptor>> {
        let services = Self::enumerate_external_services()?;
        let mut out = Vec::with_capacity(services.len());
        for (disc, service) in services {
            out.push(disc.descriptor);
            unsafe { IOObjectRelease(service) };
        }
        Ok(out)
    }

    fn get_vcp(&self, display_id: &str, vcp_code: u8, read_wait_ms: u64) -> Result<VcpValue> {
        let av = self.open_av_service_by_id(display_id)?;

        // Get VCP Feature (0x01): [0x82, 0x01, vcp_code, checksum]
        let mut packet = [0x82u8, 0x01, vcp_code, 0];
        packet[3] = ddc_write_checksum(&packet[..3]);

        // Apple Silicon DCPAVServiceProxy is noticeably more reliable with a double-write preamble.
        for i in 0..2 {
            av.write_i2c(&packet)
                .map_err(|code| PortShiftError::DdcCommunication {
                    operation: format!("get_vcp(0x{vcp_code:02X}) write"),
                    detail: format!("IOAVServiceWriteI2C 返回 0x{code:08X}"),
                    attempts: 1,
                })?;
            if i == 0 {
                thread::sleep(Duration::from_millis(10));
            }
        }

        let wait_ms = read_wait_ms.max(40);
        thread::sleep(Duration::from_millis(wait_ms));

        let mut reply = [0u8; 11];
        av.read_i2c(&mut reply)
            .map_err(|code| PortShiftError::DdcCommunication {
                operation: format!("get_vcp(0x{vcp_code:02X}) read"),
                detail: format!("IOAVServiceReadI2C 返回 0x{code:08X}"),
                attempts: 1,
            })?;

        if reply[2] != 0x02 {
            return Err(PortShiftError::DdcCommunication {
                operation: format!("get_vcp(0x{vcp_code:02X})"),
                detail: format!(
                    "响应头异常 (opcode=0x{:02X}, raw={:02X?})",
                    reply[2], reply
                ),
                attempts: 1,
            });
        }
        if reply[3] == 0x01 {
            return Err(PortShiftError::UnsupportedVcp(vcp_code));
        }
        if reply[4] != vcp_code {
            return Err(PortShiftError::DdcCommunication {
                operation: format!("get_vcp(0x{vcp_code:02X})"),
                detail: format!(
                    "返回的 VCP 码不匹配 (期望 0x{vcp_code:02X}, 实际 0x{:02X})",
                    reply[4]
                ),
                attempts: 1,
            });
        }

        let max = u16::from_be_bytes([reply[6], reply[7]]);
        let current = u16::from_be_bytes([reply[8], reply[9]]);
        Ok(VcpValue { current, max })
    }

    fn set_vcp(&self, display_id: &str, vcp_code: u8, value: u16) -> Result<()> {
        let av = self.open_av_service_by_id(display_id)?;

        // Set VCP Feature (0x03): [0x84, 0x03, vcp_code, val_hi, val_lo, checksum]
        let mut packet = [
            0x84u8,
            0x03,
            vcp_code,
            ((value >> 8) & 0xFF) as u8,
            (value & 0xFF) as u8,
            0,
        ];
        packet[5] = ddc_write_checksum(&packet[..5]);

        for i in 0..2 {
            av.write_i2c(&packet)
                .map_err(|code| PortShiftError::DdcCommunication {
                    operation: format!("set_vcp(0x{vcp_code:02X}={value})"),
                    detail: format!("IOAVServiceWriteI2C 返回 0x{code:08X}"),
                    attempts: 1,
                })?;
            if i == 0 {
                thread::sleep(Duration::from_millis(10));
            }
        }
        Ok(())
    }

    fn get_capabilities(&self, display_id: &str, read_wait_ms: u64) -> Result<String> {
        let av = self.open_av_service_by_id(display_id)?;
        let wait_ms = read_wait_ms.clamp(40, 250);
        let mut full_bytes: Vec<u8> = Vec::with_capacity(512);
        let mut offset: u16 = 0;

        for _chunk in 0..48 {
            let mut req = [
                0x83u8,
                0xF3,
                ((offset >> 8) & 0xFF) as u8,
                (offset & 0xFF) as u8,
                0,
            ];
            req[4] = ddc_write_checksum(&req[..4]);

            av.write_i2c(&req)
                .map_err(|code| PortShiftError::DdcCommunication {
                    operation: format!("capabilities write offset={offset}"),
                    detail: format!("IOAVServiceWriteI2C 返回 0x{code:08X}"),
                    attempts: 1,
                })?;

            thread::sleep(Duration::from_millis(wait_ms));

            let mut reply = [0u8; 38];
            av.read_i2c(&mut reply)
                .map_err(|code| PortShiftError::DdcCommunication {
                    operation: format!("capabilities read offset={offset}"),
                    detail: format!("IOAVServiceReadI2C 返回 0x{code:08X}"),
                    attempts: 1,
                })?;

            let payload_len = (reply[1] & 0x7F) as usize;
            if reply[2] != 0xE3 || payload_len <= 3 {
                break;
            }

            let data_len = (payload_len - 3).min(reply.len().saturating_sub(6));
            if data_len == 0 {
                break;
            }

            let slice = &reply[5..5 + data_len];
            full_bytes.extend_from_slice(slice);
            offset = offset.saturating_add(data_len as u16);

            thread::sleep(Duration::from_millis(10));
        }

        if full_bytes.is_empty() {
            return Err(PortShiftError::CapabilitiesParse(
                "未能从显示器读取到任何 Capabilities 数据".into(),
            ));
        }

        let cleaned: String = full_bytes
            .into_iter()
            .filter(|&b| b == b'\t' || (0x20..=0x7E).contains(&b))
            .map(char::from)
            .collect();

        Ok(cleaned)
    }
}

fn get_cf_string_property(entry: IoRegistryEntry, key: &str) -> Option<String> {
    let cf_key = CFString::new(key);
    let raw = unsafe {
        IORegistryEntryCreateCFProperty(entry, cf_key.as_concrete_TypeRef(), kCFAllocatorDefault, 0)
    };
    if raw.is_null() {
        return None;
    }
    unsafe {
        if core_foundation_sys::base::CFGetTypeID(raw)
            == core_foundation_sys::string::CFStringGetTypeID()
        {
            let s = CFString::wrap_under_create_rule(raw as CFStringRef);
            Some(s.to_string())
        } else {
            CFRelease(raw);
            None
        }
    }
}

fn read_display_attributes(
    entry: IoRegistryEntry,
) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let cf_key = CFString::new("DisplayAttributes");
    let raw = unsafe {
        IORegistryEntryCreateCFProperty(entry, cf_key.as_concrete_TypeRef(), kCFAllocatorDefault, 0)
    };
    if raw.is_null() {
        return None;
    }

    let is_dict = unsafe {
        core_foundation_sys::base::CFGetTypeID(raw)
            == core_foundation_sys::dictionary::CFDictionaryGetTypeID()
    };
    if !is_dict {
        unsafe { CFRelease(raw) };
        return None;
    }

    let dict: CFDictionary<CFString, *const c_void> =
        unsafe { CFDictionary::wrap_under_create_rule(raw as CFDictionaryRef) };

    let prod_key = CFString::new("ProductAttributes");
    let prod_ptr = dict.find(&prod_key)?;
    let prod_raw = *prod_ptr as CFTypeRef;
    if prod_raw.is_null() {
        return None;
    }

    let prod_is_dict = unsafe {
        core_foundation_sys::base::CFGetTypeID(prod_raw)
            == core_foundation_sys::dictionary::CFDictionaryGetTypeID()
    };
    if !prod_is_dict {
        return None;
    }

    let prod_dict: CFDictionary<CFString, *const c_void> =
        unsafe { CFDictionary::wrap_under_get_rule(prod_raw as CFDictionaryRef) };

    let product_name = cf_dict_get_string(&prod_dict, "ProductName");
    let manufacturer = cf_dict_get_string(&prod_dict, "ManufacturerID");
    let serial = cf_dict_get_string(&prod_dict, "AlphanumericSerialNumber")
        .or_else(|| cf_dict_get_number_string(&prod_dict, "SerialNumber"));

    if product_name.is_some() || manufacturer.is_some() || serial.is_some() {
        Some((product_name, manufacturer, serial))
    } else {
        None
    }
}

fn cf_dict_get_string(
    dict: &CFDictionary<CFString, *const c_void>,
    key: &str,
) -> Option<String> {
    let k = CFString::new(key);
    let val_ptr = dict.find(&k)?;
    let raw = *val_ptr as CFTypeRef;
    if raw.is_null() {
        return None;
    }
    unsafe {
        if core_foundation_sys::base::CFGetTypeID(raw)
            == core_foundation_sys::string::CFStringGetTypeID()
        {
            Some(CFString::wrap_under_get_rule(raw as CFStringRef).to_string())
        } else {
            None
        }
    }
}

fn cf_dict_get_number_string(
    dict: &CFDictionary<CFString, *const c_void>,
    key: &str,
) -> Option<String> {
    let k = CFString::new(key);
    let val_ptr = dict.find(&k)?;
    let raw = *val_ptr as CFTypeRef;
    if raw.is_null() {
        return None;
    }
    unsafe {
        if core_foundation_sys::base::CFGetTypeID(raw)
            == core_foundation_sys::number::CFNumberGetTypeID()
        {
            let num = CFNumber::wrap_under_get_rule(raw as core_foundation_sys::number::CFNumberRef);
            num.to_i64().map(|n| n.to_string())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_apple_silicon_pipeline_keys() {
        assert_eq!(
            extract_pipeline_key("IOService:/AppleARMPE/arm-io@10F00000/AppleH16GFamilyIO/dispext0@84000000/IOMobileFramebufferShim"),
            Some("ext0".to_string())
        );
        assert_eq!(
            extract_pipeline_key("IOService:/AppleARMPE/arm-io@10F00000/AppleH16GFamilyIO/dcpext0@86E00000/dcpav/DCPAVServiceProxy"),
            Some("ext0".to_string())
        );
        assert_eq!(
            extract_pipeline_key("IOService:/AppleARMPE/arm-io@10F00000/AppleH16GFamilyIO/disp0@A000000/IOMobileFramebufferShim"),
            Some("0".to_string())
        );
    }
}

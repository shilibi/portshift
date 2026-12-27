use std::net::UdpSocket;

use crate::error::{PortShiftError, Result};

/// Parses a MAC address string in formats like `AA:BB:CC:DD:EE:FF`, `AA-BB-CC-DD-EE-FF`, or `AABBCCDDEEFF`.
pub fn parse_mac(mac: &str) -> Result<[u8; 6]> {
    let cleaned: String = mac
        .trim()
        .chars()
        .filter(|c| !matches!(c, ':' | '-' | '.' | ' '))
        .collect();

    if cleaned.len() != 12 || !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(PortShiftError::InvalidMacAddress(mac.to_string()));
    }

    let mut bytes = [0u8; 6];
    for (idx, chunk) in cleaned.as_bytes().chunks_exact(2).enumerate() {
        let hex_str = std::str::from_utf8(chunk)
            .map_err(|_| PortShiftError::InvalidMacAddress(mac.to_string()))?;
        bytes[idx] = u8::from_str_radix(hex_str, 16)
            .map_err(|_| PortShiftError::InvalidMacAddress(mac.to_string()))?;
    }
    Ok(bytes)
}

/// Builds the standard 102-byte Wake-on-LAN magic packet (6x 0xFF + 16x MAC).
pub fn build_magic_packet(mac: [u8; 6]) -> [u8; 102] {
    let mut packet = [0u8; 102];
    packet[..6].fill(0xFF);
    for i in 0..16 {
        let offset = 6 + i * 6;
        packet[offset..offset + 6].copy_from_slice(&mac);
    }
    packet
}

/// Sends a Wake-on-LAN UDP magic packet to `broadcast_addr` (default `255.255.255.255:9`).
pub fn send_magic_packet(mac_str: &str, broadcast_addr: Option<&str>) -> Result<()> {
    let mac = parse_mac(mac_str)?;
    let packet = build_magic_packet(mac);
    let target = broadcast_addr
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("255.255.255.255:9");

    // Append default port 9 if the user only entered an IP like "10.0.0.255".
    let target_with_port = if target.contains(':') {
        target.to_string()
    } else {
        format!("{target}:9")
    };

    let socket = UdpSocket::bind("0.0.0.0:0")
        .map_err(|e| PortShiftError::WolSendFailed(format!("无法绑定 UDP Socket: {e}")))?;
    socket
        .set_broadcast(true)
        .map_err(|e| PortShiftError::WolSendFailed(format!("无法开启 UDP 广播: {e}")))?;
    socket
        .send_to(&packet, &target_with_port)
        .map_err(|e| PortShiftError::WolSendFailed(format!("发送到 {target_with_port} 失败: {e}")))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multiple_mac_formats() {
        let expected = [0xA0, 0xAD, 0x9F, 0xC7, 0x0B, 0x17];
        assert_eq!(parse_mac("A0:AD:9F:C7:0B:17").unwrap(), expected);
        assert_eq!(parse_mac("a0-ad-9f-c7-0b-17").unwrap(), expected);
        assert_eq!(parse_mac("A0AD9FC70B17").unwrap(), expected);
    }

    #[test]
    fn rejects_invalid_mac() {
        assert!(parse_mac("ZZ:AD:9F:C7:0B:17").is_err());
        assert!(parse_mac("A0:AD:9F").is_err());
    }

    #[test]
    fn builds_valid_102_byte_magic_packet() {
        let mac = [0xA0, 0xAD, 0x9F, 0xC7, 0x0B, 0x17];
        let packet = build_magic_packet(mac);
        assert_eq!(packet.len(), 102);
        assert_eq!(&packet[..6], &[0xFF; 6]);
        for i in 0..16 {
            assert_eq!(&packet[6 + i * 6..6 + (i + 1) * 6], &mac);
        }
    }
}

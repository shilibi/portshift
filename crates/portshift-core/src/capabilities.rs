use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Parsed representation of a monitor's DDC/CI VCP 0xF3 capabilities string.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedCapabilities {
    pub raw: String,
    pub model: Option<String>,
    pub mccs_version: Option<String>,
    /// Map of VCP feature code -> list of supported values (empty if discrete values not enumerated).
    pub vcp: BTreeMap<u8, Vec<u16>>,
    /// Exact firmware order of supported input codes under `60(...)`, if present.
    pub input_codes_raw_order: Vec<u16>,
    /// Exact excerpt like `60(11 12 0F 10)` for UI display.
    pub input_excerpt: Option<String>,
}

impl ParsedCapabilities {
    /// Parses a DDC/CI capabilities string such as:
    /// `(prot(monitor)type(lcd)model(P275MV PLUS)cmds(01 02 03 07 0C E3 F3)vcp(02 04 10 60(11 12 0F 10) 62)mccs_ver(2.1))`
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim().trim_matches('\0').trim();
        let mut parsed = ParsedCapabilities {
            raw: trimmed.to_string(),
            ..Default::default()
        };

        if trimmed.is_empty() {
            return parsed;
        }

        // Strip outermost matching parentheses if present.
        let inner = strip_outer_parens(trimmed);

        parsed.model = extract_named_section(inner, "model").map(|s| s.trim().to_string());
        parsed.mccs_version =
            extract_named_section(inner, "mccs_ver").map(|s| s.trim().to_string());

        if let Some(vcp_body) = extract_named_section(inner, "vcp") {
            let (vcp_map, input_raw, input_excerpt) = parse_vcp_section(vcp_body);
            parsed.vcp = vcp_map;
            parsed.input_codes_raw_order = input_raw;
            parsed.input_excerpt = input_excerpt;
        }

        parsed
    }

    /// Returns sorted, deduplicated supported input codes (VCP 0x60).
    pub fn input_codes(&self) -> Vec<u16> {
        let mut codes: Vec<u16> = self.vcp.get(&0x60).cloned().unwrap_or_default();
        codes.sort_unstable();
        codes.dedup();
        codes
    }

    /// Returns true if brightness (VCP 0x10) is advertised in the capabilities string.
    pub fn supports_brightness(&self) -> bool {
        self.vcp.contains_key(&0x10)
    }
}

fn strip_outer_parens(s: &str) -> &str {
    let bytes = s.as_bytes();
    if bytes.first() == Some(&b'(') && bytes.last() == Some(&b')') {
        // Verify that the opening '(' matches the final ')'.
        let mut depth = 0i32;
        for (idx, &b) in bytes.iter().enumerate() {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 && idx + 1 < bytes.len() {
                        return s;
                    }
                }
                _ => {}
            }
        }
        return &s[1..s.len() - 1];
    }
    s
}

/// Finds `name(...)` at top level of `src` (case-insensitive) and returns the inner slice.
fn extract_named_section<'a>(src: &'a str, name: &str) -> Option<&'a str> {
    let lower = src.to_ascii_lowercase();
    let needle = format!("{}(", name.to_ascii_lowercase());
    let mut search_start = 0usize;

    while let Some(rel_pos) = lower[search_start..].find(&needle) {
        let start = search_start + rel_pos;
        // Make sure it's not part of a longer identifier (e.g. "submodel(").
        if start > 0 {
            let prev = src.as_bytes()[start - 1];
            if prev.is_ascii_alphanumeric() || prev == b'_' {
                search_start = start + needle.len();
                continue;
            }
        }
        let body_start = start + needle.len();
        let mut depth = 1i32;
        for (offset, ch) in src[body_start..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&src[body_start..body_start + offset]);
                    }
                }
                _ => {}
            }
        }
        return Some(&src[body_start..]);
    }
    None
}

fn parse_vcp_section(body: &str) -> (BTreeMap<u8, Vec<u16>>, Vec<u16>, Option<String>) {
    let mut map: BTreeMap<u8, Vec<u16>> = BTreeMap::new();
    let mut input_raw_order = Vec::new();
    let mut input_excerpt = None;

    let bytes = body.as_bytes();
    let mut i = 0usize;
    let len = bytes.len();

    while i < len {
        // Skip whitespace
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }

        // Read hex token for VCP code
        let token_start = i;
        while i < len && bytes[i].is_ascii_hexdigit() {
            i += 1;
        }
        if i == token_start {
            // Skip unexpected char (e.g. stray paren)
            i += 1;
            continue;
        }

        let code_str = &body[token_start..i];
        let Ok(code) = u8::from_str_radix(code_str, 16) else {
            continue;
        };

        // Skip whitespace before possible '('
        let mut j = i;
        while j < len && bytes[j].is_ascii_whitespace() {
            j += 1;
        }

        let mut values = Vec::new();
        if j < len && bytes[j] == b'(' {
            let val_start = j + 1;
            let mut depth = 1i32;
            j += 1;
            while j < len && depth > 0 {
                match bytes[j] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            let val_end = if depth == 0 { j - 1 } else { j };
            let val_slice = &body[val_start..val_end];

            for tok in val_slice.split(|c: char| !c.is_ascii_hexdigit()) {
                if tok.is_empty() {
                    continue;
                }
                if let Ok(v) = u16::from_str_radix(tok, 16) {
                    values.push(v);
                }
            }

            if code == 0x60 {
                input_raw_order = values.clone();
                input_excerpt = Some(format!("60({})", val_slice.trim()));
            }
            i = j;
        }

        map.entry(code).or_default().extend(values);
    }

    (map, input_raw_order, input_excerpt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_p275mv_plus_capabilities() {
        let raw = "(prot(monitor)type(lcd)model(P275MV PLUS)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(05 06 08 0B) 60(11 12 0F 10) 62 8D AC AE B2 B6 C6 C8 CA CC(01 02 0D) D6(01 04 05) DF)mswhql(1)asset_eep(40)mccs_ver(2.1))";
        let cap = ParsedCapabilities::parse(raw);

        assert_eq!(cap.model.as_deref(), Some("P275MV PLUS"));
        assert_eq!(cap.mccs_version.as_deref(), Some("2.1"));
        assert_eq!(cap.input_codes(), vec![15, 16, 17, 18]);
        assert_eq!(cap.input_codes_raw_order, vec![0x11, 0x12, 0x0F, 0x10]);
        assert_eq!(cap.input_excerpt.as_deref(), Some("60(11 12 0F 10)"));
        assert!(cap.supports_brightness());
    }

    #[test]
    fn parses_usbc_and_lowercase_hex() {
        let raw = "(prot(monitor)model(Dell U2723QE)vcp(10 60(0f 11 1b))mccs_ver(2.2))";
        let cap = ParsedCapabilities::parse(raw);

        assert_eq!(cap.model.as_deref(), Some("Dell U2723QE"));
        assert_eq!(cap.input_codes(), vec![15, 17, 27]);
        assert_eq!(cap.mccs_version.as_deref(), Some("2.2"));
    }

    #[test]
    fn handles_malformed_or_truncated_capabilities() {
        let raw = "(prot(monitor)vcp(10 60(0F 10";
        let cap = ParsedCapabilities::parse(raw);
        assert_eq!(cap.input_codes(), vec![15, 16]);
    }
}

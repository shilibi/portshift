# PortShift

**Cross-platform DDC/CI monitor input switcher for macOS (Apple Silicon) & Windows**

[English](./README.en.md) | [简体中文](./README.md)

PortShift enables dual-host desktop setups sharing a single high-refresh external monitor (for example, **Mac via single USB-C cable + Windows via DisplayPort & USB-B upstream**) to switch video, audio, and the monitor's built-in USB Hub/KVM peripherals with **the exact same global keyboard shortcut on both computers** — no VCP code lookups and no expensive hardware KVM required.

---

## Download

Prebuilt installers and standalone CLI binaries are available on the [GitHub Releases](https://github.com/shilibi/portshift/releases/latest) page:

- **macOS (Apple Silicon M1–M4)**: `PortShift_*_aarch64.dmg` (desktop app) & `portshift-*-macos-arm64.tar.gz` (CLI)
- **Windows (x64)**: `PortShift_*_x64-setup.exe` / `PortShift_*_x64_en-US.msi` (desktop app) & `portshift-*-windows-x64.zip` (CLI)

> **macOS Gatekeeper note**: For the first launch of an unsigned/unnotarized build, right-click `PortShift.app` → **Open** (or allow it in **System Settings → Privacy & Security**), and grant **Accessibility** permission to enable global hotkeys.

---

## Key Features

- **Zero-Lookup Auto-Discovery**: Reads the monitor's DDC/CI Capabilities (`VCP 0xF3`) to parse real firmware `60(...)` input codes and automatically marks the currently active port as the local machine (for example, tested on Titan Army P275MV PLUS: `0x0F (15)` = USB-C, `0x10 (16)` = DP, `0x11 (17)` = HDMI 1, `0x12 (18)` = HDMI 2).
- **Native Cross-Platform Core Engine (`portshift-core`)**:
  - **macOS (Apple Silicon M1–M4)**: Communicates directly via `IOKit` + `DCPAVServiceProxy` + `IOAVServiceReadI2C` / `WriteI2C`, automatically filtering out built-in panels and unattached placeholder nodes.
  - **Windows 10 / 11 (x64 & ARM64)**: Uses native Win32 `Dxva2.dll` (`GetPhysicalMonitorsFromHMONITOR` / `GetVCPFeatureAndVCPFeatureReply` / `SetVCPFeature` / `CapabilitiesRequestAndCapabilitiesReply`).
- **Symmetric Blind-Switch Global Hotkeys**: Bind a single "switch to peer machine" shortcut (e.g. `⌃⌥S` on macOS ↔ `Ctrl+Alt+S` on Windows), plus optional direct per-port hotkeys.
- **DDC/CI Reliability Tuning**: Built-in automatic retries (default 3) and tunable `read_wait_ms` (default 120 ms) for MiniLED, high-refresh, and HDR monitors.
- **Wake-on-LAN (WOL) Integration**: Automatically sends a UDP magic packet with an optional delay before switching inputs so sleeping peers wake up cleanly.
- **Unified Config & One-Click Peer Export**: `config.toml` automatically swaps `local_input` ↔ `target_input` when exporting for the opposite machine.
- **Standalone CLI (`portshift`)**: Easy integration with Raycast, Alfred, Stream Deck, AutoHotkey, or shell scripts (supports `--json`).

---

## Repository Structure

```text
├── crates/
│   ├── portshift-core/     # Cross-platform DDC/CI drivers, Capabilities parser, config & WOL
│   └── portshift-cli/      # Lightweight CLI binary (`portshift`)
├── src-tauri/              # Tauri v2 desktop backend (tray popover, global hotkeys, HUD, autostart)
├── src/                    # React + TypeScript + Tailwind UI (popover, 3-step wizard, settings, HUD)
├── .github/workflows/      # Automated CI & release workflow for macOS ARM64 and Windows x64
├── PRD.md                  # Product Requirements Document
└── ui-design.html          # Interactive UI prototype
```

---

## Getting Started

### Prerequisites

- Rust (1.80+)
- Node.js (20+)

### 1. Run Core Tests & CLI

```bash
# Run cross-platform unit tests (Capabilities parser, retry logic, peer config sync, WOL)
cargo test -p portshift-core

# Build the standalone CLI
cargo build --release -p portshift-cli

# Probe connected external displays and real VCP 0x60 firmware codes
./target/release/portshift probe

# Switch input source (decimal, 0x hex, custom alias, or omit to use default target)
./target/release/portshift switch 16
./target/release/portshift switch 0x10
./target/release/portshift switch "Windows"

# Adjust hardware brightness (VCP 0x10)
./target/release/portshift brightness 50

# Export symmetric config.toml for the peer computer
./target/release/portshift config --peer
```

### 2. Develop & Build Desktop App (Tauri v2)

```bash
npm install

# Launch desktop app in dev mode
npm run tauri dev

# Build release installer (macOS .dmg / Windows .msi & .exe)
npm run tauri build
```

---

## Configuration Path

- **macOS / Linux**: `~/.config/portshift/config.toml`
- **Windows**: `%APPDATA%\PortShift\config.toml`

Example:

```toml
[general]
autostart = true
show_hud = true
onboarding_completed = true
local_host_label = "Mac"

[hotkey]
switch_target = "Control+Alt+S"
local_input = 15
target_input = 16

[display]
model = "P275MV PLUS"
read_wait_ms = 120
retry_count = 3
retry_interval_ms = 80

[wol]
enabled = true
target_input = 16
mac_address = "A0:AD:9F:C7:0B:17"
broadcast_addr = "255.255.255.255:9"
delay_ms = 2000
```

---

## Troubleshooting

1. **Monitor does not respond to DDC/CI**: Ensure `DDC/CI` is enabled in your monitor's physical OSD menu. If HDR causes occasional packet drops, increase `read_wait_ms` to `150–200ms` and keep `retry_count = 3`.
2. **Global hotkeys do not trigger on macOS**: Grant permission to PortShift in **System Settings → Privacy & Security → Accessibility**.
3. **Apple Silicon video connection**: Prefer direct USB-C / Thunderbolt or USB-C-to-DisplayPort cables; built-in HDMI ports on some Apple Silicon Macs may not pass DDC/CI reliably.

---

## License

MIT

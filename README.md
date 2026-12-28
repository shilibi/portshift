# PortShift

**Free, open-source cross-platform DDC/CI monitor input switcher for macOS (Apple Silicon M1–M4) and Windows 10/11.**

[English](./README.md) | [简体中文](./README.zh-CN.md) | [Website & Docs](https://shilibi.github.io/portshift/) | [Download Latest Release](https://github.com/shilibi/portshift/releases/latest)

PortShift solves the #1 pain point for dual-computer desk setups sharing one high-refresh 4K monitor (such as a **Mac connected via single USB-C cable + a Windows PC connected via DisplayPort & USB-B upstream**): press the **exact same global keyboard shortcut** on either computer (e.g. `⌃⌥S` on macOS ↔ `Ctrl+Alt+S` on Windows) to instantly switch video, audio, and your monitor's built-in USB Hub/KVM peripherals — with zero VCP code lookups and no external hardware KVM.

---

## Why PortShift? (Feature Comparison)

Looking for a **free macOS alternative to Twinkle Tray**, a **free hotkey alternative to BetterDisplay**, or a **unified macOS + Windows DDC/CI input switcher**?

| Feature | **PortShift** | BetterDisplay | m1ddc | Twinkle Tray | ControlMyMonitor | display-switch |
| --- | :---: | :---: | :---: | :---: | :---: | :---: |
| **macOS (Apple Silicon M1–M4)** | ✅ Native `IOAVService` | ✅ | ✅ CLI only | ❌ Windows only | ❌ Windows only | ✅ |
| **Windows 10 / 11** | ✅ Native `Dxva2.dll` | ❌ macOS only | ❌ macOS only | ✅ | ✅ | ✅ |
| **Free & Open Source (MIT)** | ✅ 100% Free | ⚠️ Hotkeys are Pro | ✅ | ✅ | ✅ Freeware | ✅ |
| **GUI Tray Popover + Onboarding Wizard** | ✅ | ✅ | ❌ | ✅ | ⚠️ Utility UI | ❌ Daemon only |
| **Global Blind-Switch Hotkeys** | ✅ Free | ⚠️ Paid Pro | ❌ Needs wrapper | ✅ | ❌ Needs script | ⚠️ USB-trigger only |
| **Auto-Discover VCP `0x60` Firmware Codes** | ✅ Auto-parses `0xF3` | ✅ | ⚠️ Manual CLI | ⚠️ Manual | ⚠️ Manual table | ❌ Manual config |
| **Symmetric Peer Config Export** | ✅ One-click TOML | ❌ | ❌ | ❌ | ❌ | ❌ |
| **Built-in Wake-on-LAN (WOL) Before Switch** | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ |
| **Standalone CLI (`--json`)** | ✅ `portshift` | ⚠️ Pro | ✅ | ✅ | ✅ | ❌ |

---

## Download & Install

Prebuilt desktop installers and standalone CLI binaries are published on [GitHub Releases](https://github.com/shilibi/portshift/releases/latest):

| Platform | Desktop App Installer | Standalone CLI |
| --- | --- | --- |
| **macOS (Apple Silicon M1–M4)** | `PortShift_*_aarch64.dmg` | `portshift-*-macos-arm64.tar.gz` |
| **Windows (x64)** | `PortShift_*_x64-setup.exe` / `PortShift_*_x64_en-US.msi` | `portshift-*-windows-x64.zip` |

> **macOS first-launch note (Gatekeeper quarantine)**:
> PortShift is distributed as free open-source software without paid Apple Developer ID notarization. On Apple Silicon Macs, apps downloaded via a browser receive the `com.apple.quarantine` attribute and may display `“PortShift” is damaged and can’t be opened` (the file is not actually damaged).
>
> After dragging `PortShift.app` into `/Applications`, remove the quarantine attribute in Terminal:
>
> ```bash
> xattr -cr /Applications/PortShift.app
> ```
>
> Then launch PortShift and grant **Accessibility** permission in **System Settings → Privacy & Security → Accessibility** to enable global hotkeys.

---

## Key Features

- **Zero-Lookup Auto-Discovery (`VCP 0xF3`)**: Directly queries the monitor's DDC/CI Capabilities string to discover real manufacturer `60(...)` input codes and automatically identifies the currently active port as your local machine.
- **Native Rust DDC/CI Core (`portshift-core`)**:
  - **macOS Apple Silicon**: Direct `IOKit` + `DCPAVServiceProxy` + `IOAVServiceReadI2C` / `WriteI2C` communication, automatically skipping built-in panels and unattached dummy proxy nodes.
  - **Windows 10 / 11**: Direct Win32 `Dxva2.dll` (`GetPhysicalMonitorsFromHMONITOR`, `GetVCPFeatureAndVCPFeatureReply`, `SetVCPFeature`, `CapabilitiesRequestAndCapabilitiesReply`).
- **3-Step Onboarding Wizard & Tray Popover**: Verify DDC/CI connectivity, rename ports, hide unused inputs, test-switch safely, adjust hardware brightness (`VCP 0x10`), and bind symmetric shortcuts in under a minute.
- **DDC/CI Reliability Tuning for MiniLED & HDR**: Automatic write/read retries (default 3 attempts) and configurable `read_wait_ms` (default 120 ms) to prevent packet drops on high-refresh or HDR displays.
- **Wake-on-LAN (WOL) Pre-Switch**: Send a UDP magic packet and wait `delay_ms` before switching inputs so a sleeping Windows/Mac host wakes up instead of showing a black screen.
- **One-Click Peer Config Sync**: Exports a symmetric `config.toml` with `local_input` and `target_input` automatically swapped for the opposite computer.
- **Lightweight Architecture**: Written in Rust + Tauri v2, zero telemetry, 100% offline (except optional LAN WOL), tiny installers (~3.8 MB macOS DMG / ~2.3 MB Windows setup).

---

## Verified Compatible Monitors

Many monitors use non-standard VCP `0x60` input values (for example, mapping USB-C to `0x0F` instead of `0x1B`). PortShift reads these directly from monitor firmware so you never have to guess.

| Monitor Model | Connection Setup | Firmware `60(...)` Codes | Verified Mapping | Platform Tested |
| --- | --- | --- | --- | --- |
| **Titan Army P275MV PLUS** (泰坦军团 P275MV PLUS) | Mac USB-C (1-cable KVM) + Win DP & USB-B | `60(11 12 0F 10)` | `15 (0x0F)` = Type-C, `16 (0x10)` = DP, `17 (0x11)` = HDMI 1, `18 (0x12)` = HDMI 2 | macOS M4 & Windows 11 |

Using PortShift on another monitor? Share your `portshift probe` output in the [Verified Compatible Monitors Issue](https://github.com/shilibi/portshift/issues) to help other users!

---

## CLI Usage (`portshift`)

PortShift includes a standalone CLI binary for Raycast, Alfred, Stream Deck, AutoHotkey, or shell automation:

```bash
# Probe external displays, MCCS version, real VCP 0x60 codes, and brightness
portshift probe

# Machine-readable JSON output for scripts / Raycast
portshift probe --json

# Switch input by decimal code, 0x hex code, custom alias, or default peer target
portshift switch 16
portshift switch 0x10
portshift switch "Windows"
portshift switch

# Read or set hardware brightness (VCP 0x10, 0-100)
portshift brightness
portshift brightness 50

# Send Wake-on-LAN magic packet
portshift wol A0:AD:9F:C7:0B:17

# Export symmetric config.toml for the opposite host
portshift config --peer
```

---

## Configuration

- **macOS / Linux**: `~/.config/portshift/config.toml`
- **Windows**: `%APPDATA%\PortShift\config.toml`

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

## FAQ & Troubleshooting

### Can PortShift switch both the screen and my keyboard/mouse together?
Yes — if your monitor has a built-in USB Hub/KVM (for example, Mac connected via USB-C and Windows connected via DP + USB-B upstream), set **USB Selection / KVM = Auto (Follow Video Source)** in your monitor's OSD menu. Switching the video input via PortShift will automatically route USB peripherals to the active computer.

### Why didn't DDC/CI respond on my monitor?
1. Confirm **DDC/CI** is enabled in the monitor's physical OSD menu.
2. On **Apple Silicon Macs**, connect via direct **USB-C / Thunderbolt** or **USB-C to DisplayPort** — built-in HDMI ports on some M-series Macs or cheap hubs can block DDC/CI.
3. When **HDR** is enabled on some MiniLED monitors, DDC replies can be slower: increase `read_wait_ms` to `150–200` and keep `retry_count = 3` in Settings → **DDC/CI Stability**.

### macOS says “PortShift” is damaged and can’t be opened — how do I fix it?
This is macOS Gatekeeper blocking an unnotarized open-source build downloaded via a browser, not file corruption. Drag `PortShift.app` to `/Applications` and run:
```bash
xattr -cr /Applications/PortShift.app
```
If the `.dmg` itself is blocked before opening, run `xattr -cr ~/Downloads/PortShift*.dmg` first.

### Why don't global hotkeys work on macOS?
Grant permission to PortShift in **System Settings → Privacy & Security → Accessibility**.

---

## Build from Source

Requires Rust (1.80+) and Node.js (20+):

```bash
# Run Rust core & CLI unit tests
cargo test --workspace

# Build standalone CLI
cargo build --release -p portshift-cli

# Install frontend dependencies & run Tauri desktop app in dev mode
npm install
npm run tauri dev

# Build release installer (.dmg on macOS / .msi & .exe on Windows)
npm run tauri build
```

---

## Repository Structure

```text
├── crates/
│   ├── portshift-core/     # Cross-platform DDC/CI drivers (IOAVService & Dxva2), Capabilities parser, config & WOL
│   └── portshift-cli/      # Standalone CLI binary (`portshift`)
├── src-tauri/              # Tauri v2 desktop backend (tray popover, global hotkeys, HUD, autostart)
├── src/                    # React + TypeScript + Tailwind UI (popover, 3-step wizard, settings, HUD)
├── docs/                   # GitHub Pages landing page, llms.txt, and sitemap
├── .github/workflows/      # Automated CI, Pages deployment, and cross-platform Release builds
├── PRD.md                  # Product Requirements Document
└── ui-design.html          # Interactive UI design prototype
```

---

## License

[MIT](./LICENSE)

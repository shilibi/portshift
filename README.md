# PortShift

**macOS (Apple Silicon) & Windows 跨平台 DDC/CI 显示器输入源一键切换工具**

[简体中文](./README.md) | [English](./README.en.md)

PortShift 让共用同一台高刷外接显示器（如「Mac Type-C 一线通 + Windows DP + USB-B 上行」）的双主机用户，只需在两台电脑上按下**同一组全局快捷键**即可同步切换画面与显示器内置 USB Hub/KVM 外设，无需记忆 VCP 编码、无需购买硬件 KVM。

> 最新预编译安装包（macOS Apple Silicon `.dmg` / Windows `.exe` & `.msi` / 独立 CLI）可直接前往 [GitHub Releases](https://github.com/shilibi/portshift/releases/latest) 下载。

---

## 核心特性

- **零查表自动探测**：直接读取显示器 DDC/CI Capabilities (`VCP 0xF3`) 解析 `60(...)` 真实固件端口码，自动标出当前激活的本机端口（例如实测泰坦军团 P275MV PLUS：`0x0F (15)` = Type-C、`0x10 (16)` = DP、`0x11 (17)` = HDMI 1、`0x12 (18)` = HDMI 2）。
- **双端一致的原生底层引擎 (`portshift-core`)**：
  - **macOS (Apple Silicon M1–M4)**：通过 `IOKit` + `DCPAVServiceProxy` + `IOAVServiceReadI2C` / `WriteI2C` 直接通信，自动过滤内置屏节点。
  - **Windows 10 / 11 (x64 & ARM64)**：通过原生 Win32 `Dxva2.dll` (`GetPhysicalMonitorsFromHMONITOR` / `GetVCPFeatureAndVCPFeatureReply` / `SetVCPFeature` / `CapabilitiesRequestAndCapabilitiesReply`) 通信。
- **对称一键盲切 & 全局快捷键**：支持单个“切往对端主机”快捷键（如 macOS `⌃⌥S` ↔ Windows `Ctrl+Alt+S`），以及单接口直达热键。
- **DDC 稳定性优化**：内置自动重试（默认 3 次）与可调 `read_wait_ms`（默认 120ms），适配 MiniLED、高刷屏及 HDR 场景。
- **Wake-on-LAN (WOL) 联动**：切往休眠的 Windows / Mac 主机前自动发送 UDP 魔术包并可配置延迟切屏。
- **统一配置 & 一键对称导出**：`config.toml` 自动互换 `local_input` 与 `target_input`，复制粘贴即可对齐另一台电脑。
- **附带独立 CLI (`portshift`)**：方便接入 Raycast、Alfred、Stream Deck、AutoHotkey 等效率工具。

---

## 仓库结构

```text
├── crates/
│   ├── portshift-core/     # 跨平台 DDC/CI 驱动、Capabilities 解析、配置与 WOL
│   └── portshift-cli/      # 轻量级命令行工具 `portshift`
├── src-tauri/              # Tauri v2 桌面端（系统托盘、弹窗定位、全局热键、HUD、开机自启）
├── src/                    # React + TypeScript + Tailwind UI（托盘弹窗、3 步向导、设置窗、HUD）
├── .github/workflows/      # macOS ARM64 & Windows x64 自动测试与打包流水线
├── PRD.md                  # 产品需求文档
└── ui-design.html          # 可交互原型设计稿
```

---

## 快速开始

### 前置依赖

- Rust (1.80+)
- Node.js (20+)

### 1. 运行核心测试与 CLI

```bash
# 运行跨平台核心单元测试（Capabilities 解析、重试机制、配置对称导出、WOL 魔术包）
cargo test -p portshift-core

# 编译 CLI
cargo build --release -p portshift-cli

# 探测本机外接显示器与真实 VCP 0x60 固件编码
./target/release/portshift probe

# 切换输入源（支持十进制、0x十六进制、自定义别名，或留空切往默认目标）
./target/release/portshift switch 16
./target/release/portshift switch 0x10
./target/release/portshift switch "Windows"

# 调节硬件亮度 (VCP 0x10)
./target/release/portshift brightness 50

# 生成对端主机的对称 config.toml
./target/release/portshift config --peer
```

### 2. 开发与构建桌面端（Tauri v2）

```bash
npm install

# 启动桌面端开发模式
npm run tauri dev

# 构建安装包（macOS .dmg / Windows .msi）
npm run tauri build
```

---

## 配置文件路径

- **macOS / Linux**：`~/.config/portshift/config.toml`
- **Windows**：`%APPDATA%\PortShift\config.toml`

示例：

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

## 常见排查

1. **显示器未响应 DDC/CI**：确认显示器物理 OSD 菜单中的 `DDC/CI` 已设为开启；若开启 HDR 偶发丢包，可在设置中将 `read_wait_ms` 调至 `150–200ms` 并保持 `retry_count = 3`。
2. **macOS 全局快捷键无响应**：在「系统设置 → 隐私与安全性 → 辅助功能」中允许 PortShift。
3. **Apple Silicon 连接方式**：优先使用 Type-C / 雷电直连或 Type-C 转 DP；部分机型自带 HDMI 口可能无法传输 DDC/CI。

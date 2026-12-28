# PortShift

**免费开源的 macOS (Apple Silicon M1–M4) & Windows 跨平台 DDC/CI 显示器输入源一键切换工具**

[English](./README.md) | [简体中文](./README.zh-CN.md) | [项目主页与文档](https://shilibi.github.io/portshift/) | [下载最新 Release](https://github.com/shilibi/portshift/releases/latest)

PortShift 专为**双主机共用一台高刷 4K 显示器**（例如「Mac Type-C 一线通 + Windows DP + USB-B 上行」）的桌面用户打造：在 Mac 和 Windows 上按下**同一组全局快捷键**（如 macOS `⌃⌥S` ↔ Windows `Ctrl+Alt+S`），即可同步切换画面、音频与显示器内置 USB Hub/KVM 外设，无需记忆 VCP 编码、无需购买昂贵的硬件 KVM。

---

## 为什么选择 PortShift？（竞品横向对比）

如果你正在寻找 **Twinkle Tray 的 macOS 跨平台替代品**、**BetterDisplay 免费快捷键替代方案**，或者希望 Mac 和 Windows 共用同一套切屏工具与配置：

| 核心能力 | **PortShift** | BetterDisplay | m1ddc | Twinkle Tray | ControlMyMonitor | display-switch |
| --- | :---: | :---: | :---: | :---: | :---: | :---: |
| **macOS (Apple Silicon M1–M4)** | ✅ 原生 `IOAVService` | ✅ | ✅ 仅命令行 | ❌ 仅 Windows | ❌ 仅 Windows | ✅ |
| **Windows 10 / 11** | ✅ 原生 `Dxva2.dll` | ❌ 仅 macOS | ❌ 仅 macOS | ✅ | ✅ | ✅ |
| **完全免费开源 (MIT)** | ✅ 100% 免费 | ⚠️ 热键需 Pro | ✅ | ✅ | ✅ 免费闭源 | ✅ |
| **托盘快速面板 + 3 步向导** | ✅ | ✅ | ❌ | ✅ | ⚠️ 工具列表 | ❌ 仅后台进程 |
| **全局一键盲切快捷键** | ✅ 免费支持 | ⚠️ 付费功能 | ❌ 需额外包装 | ✅ | ❌ 需自写脚本 | ⚠️ 依赖 USB 触发 |
| **自动解析 VCP `0x60` 固件编码** | ✅ 自动读 `0xF3` | ✅ | ⚠️ 手动命令 | ⚠️ 手动填值 | ⚠️ 手动查表 | ❌ 手动配置 |
| **双端对称配置一键导出** | ✅ 一键互换 TOML | ❌ | ❌ | ❌ | ❌ | ❌ |
| **切屏前自动 Wake-on-LAN 唤醒** | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ |
| **独立 CLI (`--json`)** | ✅ `portshift` | ⚠️ Pro | ✅ | ✅ | ✅ | ❌ |

---

## 下载安装

前往 [GitHub Releases](https://github.com/shilibi/portshift/releases/latest) 直接下载双端安装包或独立命令行工具：

| 平台 | 桌面端安装包 | 独立命令行工具 (CLI) |
| --- | --- | --- |
| **macOS (Apple Silicon M1–M4)** | `PortShift_*_aarch64.dmg` | `portshift-*-macos-arm64.tar.gz` |
| **Windows (x64)** | `PortShift_*_x64-setup.exe` / `PortShift_*_x64_en-US.msi` | `portshift-*-windows-x64.zip` |

> **macOS 首次安装提示（Gatekeeper 隔离处理）**：
> PortShift 为免费开源分发，当前未接入付费 Apple Developer ID 公证。在 Apple Silicon macOS 上通过浏览器下载后，首次打开可能会提示 `“PortShift” is damaged and can’t be opened`（文件并未损坏，这是系统对未公证下载文件附加 `com.apple.quarantine` 隔离属性导致的拦截）。
>
> 将 `PortShift.app` 拖入「应用程序（`/Applications`）」后，在终端执行以下命令清除隔离属性即可正常启动：
>
> ```bash
> xattr -cr /Applications/PortShift.app
> ```
>
> 首次启动后，请在「系统设置 → 隐私与安全性 → 辅助功能」中允许 PortShift，以启用全局快捷键。

---

## 核心特性

- **零查表自动探测 (`VCP 0xF3`)**：直接读取显示器固件 Capabilities 字符串解析真实 `60(...)` 端口码，自动标出当前激活的本机端口，彻底告别盲猜 15 / 16 / 27。
- **纯 Rust 原生双端底层引擎 (`portshift-core`)**：
  - **macOS (Apple Silicon M1–M4)**：通过 `IOKit` + `DCPAVServiceProxy` + `IOAVServiceReadI2C` / `WriteI2C` 直接通信，自动过滤内置屏与空占位节点。
  - **Windows 10 / 11 (x64 & ARM64)**：通过原生 Win32 `Dxva2.dll` 通信。
- **对称一键盲切 & 全局快捷键**：支持单个“切往对端主机”快捷键与单接口直达热键，触发时弹出非侵入式底部 HUD 浮层反馈。
- **MiniLED / HDR 稳定性优化**：内置写入失败自动重试（默认 3 次）与可调 `read_wait_ms`（默认 120ms），解决高刷屏与 HDR 场景下偶发 I2C 丢包。
- **Wake-on-LAN (WOL) 唤醒联动**：切往休眠的 Windows / Mac 主机前自动发送 UDP 魔术包并可配置延迟切屏。
- **统一 `config.toml` & 对称一键同步**：自动互换 `local_input` 与 `target_input`，复制粘贴即可对齐另一台电脑。
- **极致轻量**：Rust + Tauri v2 打造，零遥测、完全离线运行，安装包体积仅 ~3.8 MB (macOS) / ~2.3 MB (Windows)。

---

## 已实测兼容显示器

不同显示器厂商对 VCP `0x60` 编码差异极大（例如将 Type-C 映射为 `0x0F` 而非标准 `0x1B`），PortShift 会自动从固件读取真实编码：

| 显示器型号 | 实测连线方案 | 固件 `60(...)` 返回 | 实测端口映射 | 已测系统 |
| --- | --- | --- | --- | --- |
| **泰坦军团 P275MV PLUS** (`Titan Army P275MV PLUS`) | Mac Type-C 一线通 + Win DP & USB-B 上行 | `60(11 12 0F 10)` | `15 (0x0F)` = Type-C、`16 (0x10)` = DP、`17 (0x11)` = HDMI 1、`18 (0x12)` = HDMI 2 | macOS M4 & Windows 11 |

欢迎在 [已验证兼容显示器 Issue](https://github.com/shilibi/portshift/issues) 中贴出你的 `portshift probe` 输出结果，帮助更多同型号用户！

---

## 独立 CLI 使用 (`portshift`)

方便接入 Raycast、Alfred、Stream Deck、AutoHotkey 等效率工具：

```bash
# 探测本机外接显示器、MCCS 版本、真实 VCP 0x60 固件编码及当前亮度
portshift probe

# JSON 格式输出（便于脚本/Raycast 集成）
portshift probe --json

# 切换输入源（支持十进制、0x十六进制、自定义别名，或留空切往默认目标）
portshift switch 16
portshift switch 0x10
portshift switch "Windows"
portshift switch

# 读取或调节硬件亮度 (VCP 0x10, 0-100)
portshift brightness
portshift brightness 50

# 发送 Wake-on-LAN 唤醒包
portshift wol A0:AD:9F:C7:0B:17

# 导出对端主机的对称 config.toml
portshift config --peer
```

---

## 配置文件路径

- **macOS / Linux**：`~/.config/portshift/config.toml`
- **Windows**：`%APPDATA%\PortShift\config.toml`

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

## 常见问题 (FAQ)

### 切屏时键鼠会跟着一起切吗？
会。前提是你的显示器自带 USB Hub/KVM（如 Mac 走 Type-C 一线通、Windows 走 DP + USB-B 上行），并在显示器物理 OSD 菜单中将 **USB 选择 / KVM** 设为 **自动（跟随视频源）**。用 PortShift 切换视频源时，画面、音频和键鼠会同步切过去。

### 为什么显示器不响应 DDC/CI？
1. 确认显示器物理 OSD 菜单中的 **DDC/CI** 开关已开启；
2. Apple Silicon 优先使用 **Type-C / 雷电直连** 或 **Type-C 转 DP**（部分机型自带 HDMI 口或廉价扩展坞会拦截 DDC 信号）；
3. 开启 **HDR** 时部分 MiniLED 屏响应变慢，可在设置 → **DDC/CI 稳定性** 中将 `read_wait_ms` 调至 `150–200ms` 并保持 `retry_count = 3`。

### macOS 提示 “PortShift” is damaged and can’t be opened（已损坏，无法打开）怎么办？
这是因为开源版本未做付费 Apple Developer ID 签名与公证，浏览器下载的 `.dmg` / `.app` 被 macOS 自动加上了 `com.apple.quarantine` 隔离标记。将 `PortShift.app` 拖入 `/Applications` 后，在终端执行：
```bash
xattr -cr /Applications/PortShift.app
```
若在挂载 `.dmg` 时就被拦截，也可先执行 `xattr -cr ~/Downloads/PortShift*.dmg`。

### macOS 全局快捷键没反应怎么办？
请在「系统设置 → 隐私与安全性 → 辅助功能」中勾选允许 PortShift。

---

## 从源码构建

前置依赖：Rust (1.80+) 与 Node.js (20+)

```bash
# 运行 Rust 全工作区测试
cargo test --workspace

# 编译独立 CLI
cargo build --release -p portshift-cli

# 安装前端依赖并启动桌面端开发模式
npm install
npm run tauri dev

# 打包桌面端安装包（macOS .dmg / Windows .msi & .exe）
npm run tauri build
```

---

## 开源协议

[MIT](./LICENSE)

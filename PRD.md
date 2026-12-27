# PortShift — macOS & Windows 跨平台显示器一键切换工具 PRD

> **版本**：v1.0（草案）  
> **产品代号**：`PortShift`  
> **目标平台**：macOS（Apple Silicon M1–M4，macOS 13+）、Windows（Windows 10 / 11 x64 & ARM64）  
> **核心定位**：极轻、免费开源、双端体验一致的 DDC/CI 显示器输入源与桌面 KVM 盲切工具。

---

## 1. 背景与核心痛点

越来越多桌面用户同时使用 **Mac + Windows 双主机**共用一台高刷 4K 显示器（例如通过「Mac Type-C 一线通 + Windows DP + USB-B 上行」利用显示器自带 USB Hub/KVM 路由）。但在日常切换时存在三大明显痛点：

1. **双平台割裂**：macOS 上需用 `BetterDisplay`（快捷键付费）或 `m1ddc`（纯命令行），Windows 上需用 `Twinkle Tray` 或 `ControlMyMonitor`，两边配置不互通、操作逻辑和快捷键手感不统一。
2. **显示器端口编码混乱**：不同厂商对 VCP `0x60`（Input Select）的编码各不相同。例如实测 **泰坦军团 P275MV PLUS** 的固件能力表为 `60(11 12 0F 10)`，将 Type-C 映射为 `15 (0x0F)`、DP 映射为 `16 (0x10)`，而非标准常见的 `27 (0x1B)` 与 `15 (0x0F)`。普通用户很难自己查表排错。
3. **切换体验不稳定**：Apple Silicon 存在多 `DCPAVServiceProxy` 节点与读等待超时问题；Windows 休眠待机后直接切过去可能黑屏无信号；开 HDR 或扩展坞链路下偶发 DDC 丢包。

> [!IMPORTANT]
> **产品一句话目标**：装在 Mac 和 Windows 上后，自动识别显示器真实端口编码，**两台电脑按同一个快捷键即可秒切画面与内置 USB 外设**，无需记忆 VCP 代码、无需购买昂贵硬件 KVM。

---

## 2. 目标用户与核心场景

| 场景 | 典型硬件连线 | 用户期望 |
| --- | --- | --- |
| **双机一线通 + 内置 USB Hub**（主场景） | Mac 走 Type-C 一线通；Windows 走 DP + USB-B 上行；键鼠插显示器 USB-A | 按一下键盘快捷键，画面、音频、键鼠一起切到另一台电脑 |
| **双机 + 独立多模键鼠** | 两台电脑分别直连 DP / HDMI / Type-C | 切完蓝牙通道后，一键盲切屏幕，不再伸手摸显示器背面物理按键 |
| **休眠唤醒切机** | Mac 工作时 Windows 处于睡眠状态（网卡 10M 待机） | 在 Mac 按快捷键先自动发 WOL 唤醒 Windows，随后切屏，省去手动开机 |
| **多屏协同用户** | 双外接显示器分别接入两台主机 | 一键同步切换两块屏幕的输入源 |

---

## 3. 产品设计原则

1. **零查表（Auto-Discovery First）**：软件直接读取显示器 DDC/CI Capabilities（`0xF3`）与当前输入源（`0x60`），用“当前正在看的是哪台机”反推映射，彻底隐藏十六进制技术细节。
2. **盲切优先（Hotkey First）**：核心高频动作是**不碰鼠标、按下同一组快捷键直接切去对端主机**；菜单栏/托盘 UI 仅用于状态查看、偶发点选和初次配置。
3. **双端一致，融入系统**：同一份核心代码与配置文件格式（`config.toml`），但在视觉与交互细节上分别贴合 macOS 菜单栏与 Windows 11 系统托盘的原生质感。
4. **极致轻量**：后台常驻内存目标 **< 25 MB**，CPU 空闲占用 **0%**，切屏指令触发延迟 **< 100 ms**。

---

## 4. 功能需求清单

### 4.1 P0 — MVP 核心功能（第一版必做）

| 模块 | 功能点 | 详细说明 |
| --- | --- | --- |
| **硬件探测** | 显示器枚举与精准匹配 | 自动识别所有外接 DDC/CI 显示器（型号、EDID/UUID），macOS 端自动过滤内置屏与无效 `DCPAVServiceProxy` 节点 |
| **硬件探测** | 自动读取固件输入源列表 | 通过 VCP `0xF3`（Capabilities）解析 `60(...)` 支持的所有输入源值，并读取当前 `0x60` 值自动标记为 **「本机当前接口」** |
| **快速切屏** | 托盘 / 菜单栏快速面板 | 点击托盘图标弹出轻量面板：展示当前显示器、各可用输入源卡片（显示自定义名称、端口编码、快捷键角标）、一键点击切换、快速亮度滑块 |
| **快速切屏** | 隐藏未用接口 | 允许用户勾选隐藏未插线的接口（如未使用的 HDMI 1 / HDMI 2），面板只保留常用 2 个主机选项 |
| **全局快捷键** | **对称一键盲切（Toggle / Target）** | 支持配置单个“切往对端主机”快捷键（如 Mac 上设 `⌃⌥S` 切到 `16`，Win 上设 `Ctrl+Alt+S` 切到 `15`），也支持为每个接口单独绑定快捷键（如 `⌃⌥1` / `⌃⌥2`） |
| **DDC 稳定性** | 自动重试与延迟调节 | 写入失败自动重试（默认 3 次，间隔 80ms）；提供可调 `read_wait_ms`（默认 120ms，兼容反应慢的 MiniLED 显示器） |
| **状态反馈** | 切换轻量提示（HUD / Toast） | 触发切换时弹出 1 秒非侵入式浮层提示（如 `正在切往 Windows PC (DP)`），若 DDC 通信失败则明确提示排查项（OSD DDC/CI 开关、HDR 状态） |
| **配置与自启** | 统一 `config.toml` 与开机自启 | 支持导出/导入配置片段（便于同步另一台电脑的端口别名与快捷键），提供一键开机自启开关 |

### 4.2 P1 — 进阶体验功能（第二版迭代）

| 模块 | 功能点 | 详细说明 |
| --- | --- | --- |
| **新手引导** | 3 步交互式配置向导 | Step 1：权限与 DDC/CI 连通性自检 → Step 2：自动扫描端口、自动标出本机接口并支持“试切确认对端接口” → Step 3：绑定快捷键并生成对端同步配置 |
| **局域网唤醒** | 切屏前自动 WOL 唤醒 | 为目标主机绑定 MAC 地址与广播地址；切过去前自动发送 Wake-on-LAN 魔术包，可选延迟 N 秒再发切屏指令，避免切到休眠黑屏 |
| **多屏联动** | 多显示器场景（Scene） | 将主屏与副屏绑定到同一快捷键，一键同步切换全部显示器输入源 |
| **效率生态** | 内置 CLI 子命令 | 提供 `portshift list` / `portshift switch <alias\|code>` / `portshift probe`，便于接入 Raycast、Alfred、Stream Deck、AutoHotkey |

### 4.3 P2 — 远期扩展

* **非标准厂商协议适配**：内置常见特殊机型规则库（如 LG `0xF4` 私有切源、Dell KVM `0xE7`、华硕 `asus-kvm`）。
* **切屏联动预设**：切换目标主机时可选同步调整显示器亮度或音量。
* **局域网双向协作**：手机快捷指令或本机直接向局域网内另一台 `PortShift` 发送切回指令（解决某些显示器在非激活端口不响应 DDC 的限制）。

---

## 5. 信息架构与核心交互流程

### 5.1 信息架构

```mermaid
flowchart LR
    Tray["系统托盘 / 菜单栏图标"] --> Popover["快速切换弹窗 (Popover)"]
    Tray --> ContextMenu["右键快捷菜单"]
    Popover --> InputCards["输入源卡片列表 (一键切换)"]
    Popover --> Brightness["亮度快捷滑块 (可选)"]
    Popover --> SettingsBtn["打开设置窗口"]
    SettingsBtn --> TabDisplay["显示器与端口管理"]
    SettingsBtn --> TabHotkey["全局快捷键"]
    SettingsBtn --> TabDDC["DDC/CI 稳定性与诊断"]
    SettingsBtn --> TabWOL["局域网唤醒 (WOL)"]
    SettingsBtn --> TabSync["通用与配置导入导出"]
    TabDisplay --> Wizard["3 步自动探测向导"]
```

### 5.2 一键盲切核心时序（含 WOL 与自动重试）

```mermaid
sequenceDiagram
    actor User as 用户 (在 Mac 按 ⌃⌥S)
    participant App as PortShift (macOS)
    participant LAN as 局域网 (Windows 10.0.0.53)
    participant Mon as P275MV PLUS (DDC/CI)

    User->>App: 触发全局快捷键 ⌃⌥S
    App-->>User: 显示轻量 HUD "正在切往 Windows PC..."
    opt 已配置 WOL 唤醒
        App->>LAN: 发送 UDP Wake-on-LAN 魔术包
    end
    loop 最多 3 次自动重试
        App->>Mon: IOAVServiceWriteI2C (VCP 0x60 = 0x10)
        Mon-->>App: I2C ACK 成功
    end
    Mon->>Mon: 切换视频至 DP，并自动将内置 USB Hub 切至 USB-B
    Note over User,Mon: 画面 + 音频 + 键鼠同步切换至 Windows
```

---

## 6. 跨平台技术方案

### 6.1 技术栈选型

| 层级 | 推荐方案 | 理由 |
| --- | --- | --- |
| **核心语言** | **Rust** | 零 GC、单二进制分发、内存占用极低，天然兼容 Win32 FFI 与 macOS CoreFoundation/IOKit FFI |
| **UI 框架** | **Tauri v2（Rust + 轻量前端）** 或 **纯 Rust 原生托盘 + WebView 设置页** | 托盘常驻进程极轻，设置页与引导向导开发效率高、双端视觉高度一致且自动跟随系统浅色/深色主题 |
| **托盘与热键** | `tray-icon` + `global-hotkey` | 成熟跨平台 Rust 生态，支持 macOS 菜单栏模板图标与 Windows 托盘 |
| **配置格式** | TOML (`~/.config/portshift/config.toml` / `%APPDATA%\PortShift\config.toml`) | 人类可读，方便 Git 备份或直接复制到另一台电脑 |

### 6.2 底层 DDC/CI 平台差异对照

| 能力 | macOS（Apple Silicon） | Windows 10 / 11 |
| --- | --- | --- |
| **底层接口** | `IOKit` + `DCPAVServiceProxy` + `IOAVServiceReadI2C` / `WriteI2C` | `Dxva2.dll` (`GetPhysicalMonitorsFromHMONITOR` / `SetVCPFeature` / `GetVCPFeatureAndVCPFeatureReply` / `CapabilitiesRequestAndCapabilitiesReply`) |
| **特殊权限** | 全局快捷键需申请**辅助功能（Accessibility）权限** | 普通用户权限即可；若需在管理员窗口/全屏游戏中响应快捷键，提供可选“以管理员身份启动” |
| **已知硬件限制** | M 系列机身自带 HDMI 口对部分显示器不支持 DDC（Type-C / DP 最稳） | 部分老旧驱动或转接头拦截 DDC，开启 HDR 时偶发延迟需重试 |
| **分发方式** | `.dmg`（GitHub Release）+ Homebrew Cask（不走 Mac App Store，因使用私有 `IOAVService`） | `.msi` 安装包 / 绿色单文件 `.exe` + Winget |

---

## 7. 非功能性指标

* **内存占用**：后台静默驻留（仅托盘图标，未打开设置窗）**≤ 25 MB**。
* **切换响应**：从按下热键到发出首条 DDC 写指令 **≤ 50 ms**。
* **失败容错**：单次 I2C 写入超时或无响应自动重试，连续失败后 2 秒内给出可操作的诊断提示（而不是静默无反应）。
* **隐私安全**：完全离线运行（除用户主动开启的局域网 WOL 外无任何网络请求），无遥测、无账号体系。

---

## 8. 开发里程碑规划

1. **Milestone 1（核心引擎 + CLI 验证，约 2–3 天）**
   * 完成 Rust 跨平台 DDC 抽象层（macOS `IOAVService` + Windows `Dxva2`）。
   * 实现 `Capabilities (0xF3)` 解析、`get/set input (0x60)`、重试机制与 CLI 命令。
   * 在你的实际环境（Mac M4 + Windows `10.0.0.53` + P275MV PLUS）双端实测通过。
2. **Milestone 2（托盘交互 + 全局快捷键 + 设置窗，约 3–4 天）**
   * 接入 Tauri v2 托盘弹窗、设置窗口与全局快捷键监听。
   * 实现 3 步自动探测向导、开机自启与配置导入导出。
3. **Milestone 3（进阶打磨与打包发布，约 2 天）**
   * 加入局域网 WOL 联动、多显示器场景与诊断日志导出。
   * 配置 GitHub Actions 自动构建 macOS ARM64 与 Windows x64 安装包。

---

## 9. 待确认决策项

在进入编码前，建议确认以下 3 个取舍：

1. **是否需要兼顾亮度/音量调节？** 保持极简只做“切输入源 + 1 条亮度滑块”，还是做成完整的显示器控制中心？
2. **是否需要支持 Intel Mac？** 若仅支持 Apple Silicon（M1–M4）+ Windows，底层实现会更简洁稳定。
3. **界面形态偏好**：倾向 **Tauri v2（完整可视化托盘弹窗 + 引导向导 + 设置窗）**，还是 **纯原生系统菜单 + 配置文件（极客极简版）**？

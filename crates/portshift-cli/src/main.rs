use std::process::ExitCode;

use clap::{Parser, Subcommand};
use portshift_core::{wol, AppConfig, DdcController};

#[derive(Parser)]
#[command(
    name = "portshift",
    version,
    about = "PortShift — macOS & Windows 跨平台 DDC/CI 显示器输入源一键切换工具"
)]
struct Cli {
    /// 以 JSON 格式输出结果（适合 Raycast / Alfred / 脚本集成）
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 列出所有支持 DDC/CI 的外接显示器
    List,

    /// 完整探测显示器固件 Capabilities (0xF3)、可用输入源及当前亮度
    Probe,

    /// 切换显示器输入源（支持 VCP 数值、0x 十六进制或自定义别名）
    Switch {
        /// 目标输入源（例如 16、0x10、DP、Windows，留空则切往配置的默认对端主机）
        target: Option<String>,

        /// 指定显示器（编号 1..N、型号关键词或 ID）
        #[arg(short, long)]
        display: Option<String>,

        /// 跳过 Wake-on-LAN 唤醒
        #[arg(long)]
        no_wol: bool,
    },

    /// 读取或设置显示器硬件亮度 (VCP 0x10, 0-100)
    Brightness {
        /// 目标亮度值 (0-100)，留空表示读取当前亮度
        value: Option<u16>,

        /// 指定显示器（编号 1..N、型号关键词或 ID）
        #[arg(short, long)]
        display: Option<String>,
    },

    /// 发送 Wake-on-LAN 局域网唤醒魔术包
    Wol {
        /// 目标主机 MAC 地址（留空则使用 config.toml 中的配置）
        mac: Option<String>,

        /// UDP 广播地址（默认 255.255.255.255:9）
        #[arg(short, long)]
        broadcast: Option<String>,
    },

    /// 查看或导出配置文件（含自动生成对端主机对称配置）
    Config {
        /// 输出对端主机（Mac <-> Windows）的对称 config.toml
        #[arg(long)]
        peer: bool,

        /// 打印配置文件路径
        #[arg(long)]
        path: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("错误: {err}");
            if let Some(hint) = err.diagnostic_hint() {
                eprintln!("排查建议: {hint}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> portshift_core::Result<()> {
    let config = AppConfig::load_default()?;
    let controller = DdcController::system();

    match cli.command {
        Commands::List => {
            let report = controller.probe_all(&config)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report.displays).unwrap());
                return Ok(());
            }
            if report.displays.is_empty() {
                println!("未检测到外接 DDC/CI 显示器 (backend: {})", controller.backend_name());
                return Ok(());
            }
            for d in &report.displays {
                let cur = d
                    .current_input
                    .map(|c| format!("{c} (0x{c:02X})"))
                    .unwrap_or_else(|| "未知".into());
                println!(
                    "#{idx} {name} [id={id}]  当前输入={cur}  DDC={status} ({ms}ms)",
                    idx = d.index,
                    name = d.name,
                    id = d.id,
                    status = if d.ddc_ok { "正常" } else { "异常" },
                    ms = d.probe_latency_ms
                );
            }
        }

        Commands::Probe => {
            let report = controller.probe_all(&config)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
                return Ok(());
            }
            println!(
                "PortShift Probe ({} / {}, backend: {}, 辅助功能权限: {}, 总耗时: {}ms)",
                report.os,
                report.arch,
                controller.backend_name(),
                if report.accessibility_granted {
                    "已授予"
                } else {
                    "未授予"
                },
                report.ddc_latency_ms
            );
            println!();
            for d in &report.displays {
                println!(
                    "显示器 #{}: {} (ID: {}, MCCS: {})",
                    d.index,
                    d.name,
                    d.id,
                    d.mccs_version.as_deref().unwrap_or("未知")
                );
                if let Some(ref excerpt) = d.input_cap_excerpt {
                    println!("  固件输入源能力表: {excerpt}");
                }
                if let Some(b) = d.brightness {
                    println!("  硬件亮度 (VCP 0x10): {} / {}", b.current, b.max);
                }
                println!("  已探测输入源:");
                for port in &d.inputs {
                    let marker = if port.is_current {
                        " ← 本机当前"
                    } else if port.is_default_target {
                        " ★ 默认盲切目标"
                    } else {
                        ""
                    };
                    println!(
                        "    - {:>2} ({})  [{}] {}{}",
                        port.code, port.hex, port.badge, port.label, marker
                    );
                }
            }
        }

        Commands::Switch {
            target,
            display,
            no_wol,
        } => {
            let target_code = resolve_target_code(&controller, &config, display.as_deref(), target)?;
            let res = controller.switch_input(
                display.as_deref(),
                target_code,
                &config,
                !no_wol,
            )?;

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&res).unwrap());
                return Ok(());
            }
            println!(
                "已切换 [{}] → {} (VCP 0x60 = {} / {}, 尝试 {} 次, {}ms{})",
                res.display_name,
                res.target_label,
                res.target_code,
                res.target_hex,
                res.attempts,
                res.elapsed_ms,
                if res.wol_sent { ", 已发送 WOL" } else { "" }
            );
        }

        Commands::Brightness { value, display } => match value {
            Some(v) => {
                let applied = controller.set_brightness(display.as_deref(), v, &config.display)?;
                if cli.json {
                    println!("{{\"brightness\": {applied}}}");
                } else {
                    println!("已设置硬件亮度: {applied}%");
                }
            }
            None => {
                let current = controller.get_brightness(display.as_deref(), &config.display)?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&current).unwrap());
                } else {
                    println!("当前硬件亮度: {} / {}", current.current, current.max);
                }
            }
        },

        Commands::Wol { mac, broadcast } => {
            let target_mac = mac
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| config.wol.mac_address.clone());
            let target_bcast = broadcast.or_else(|| {
                if config.wol.broadcast_addr.trim().is_empty() {
                    None
                } else {
                    Some(config.wol.broadcast_addr.clone())
                }
            });
            wol::send_magic_packet(&target_mac, target_bcast.as_deref())?;
            if cli.json {
                println!(
                    "{}",
                    serde_json::json!({
                        "wol_sent": true,
                        "mac": target_mac,
                        "broadcast": target_bcast.unwrap_or_else(|| "255.255.255.255:9".into())
                    })
                );
            } else {
                println!("已向 {target_mac} 发送 Wake-on-LAN 魔术包");
            }
        }

        Commands::Config { peer, path } => {
            if path {
                println!("{}", AppConfig::default_path().display());
                return Ok(());
            }
            let out_cfg = if peer {
                config.generate_peer_config()
            } else {
                config
            };
            println!("{}", out_cfg.to_toml_string()?);
        }
    }

    Ok(())
}

fn resolve_target_code(
    controller: &DdcController,
    config: &AppConfig,
    display_selector: Option<&str>,
    target: Option<String>,
) -> portshift_core::Result<u16> {
    let Some(raw) = target.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        if let Some(default_target) = config.hotkey.target_input {
            return Ok(default_target);
        }
        return Err(portshift_core::PortShiftError::ConfigParse(
            "未指定目标输入源，且 config.toml 中尚未设置 hotkey.target_input".into(),
        ));
    };

    // Support hex ("0x10") or decimal ("16")
    if let Some(hex_str) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
        if let Ok(code) = u16::from_str_radix(hex_str, 16) {
            return Ok(code);
        }
    }
    if let Ok(code) = raw.parse::<u16>() {
        return Ok(code);
    }

    // Match by alias or badge from probed display + config
    let report = controller.probe_all(config)?;
    let query = raw.to_ascii_lowercase();
    let display = if let Some(sel) = display_selector {
        let resolved = controller.resolve_display_id(Some(sel))?;
        report.displays.into_iter().find(|d| d.id == resolved.id)
    } else {
        report.displays.into_iter().next()
    };

    if let Some(disp) = display {
        if let Some(port) = disp.inputs.iter().find(|p| {
            p.label.to_ascii_lowercase().contains(&query)
                || p.badge.to_ascii_lowercase() == query
        }) {
            return Ok(port.code);
        }
    }

    Err(portshift_core::PortShiftError::ConfigParse(format!(
        "无法将 \"{raw}\" 解析为有效的输入源编码或别名（请先运行 `portshift probe` 查看可用接口）"
    )))
}

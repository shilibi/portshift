import { useCallback, useEffect, useState } from "react";
import {
  Monitor,
  Keyboard,
  Sliders,
  Wifi,
  ArrowLeftRight,
  Copy,
  Upload,
  Wand2,
  Save,
  Send,
  RefreshCw,
} from "lucide-react";
import { api } from "../lib/api";
import {
  formatShortcutForOs,
  keyboardEventToShortcut,
  parseDiagnosticError,
} from "../lib/platform";
import type { AppConfig, DisplayInfo, HudPayload, ProbeReport } from "../types/portshift";
import { HudBanner } from "./HudToast";

type SettingsTab = "displays" | "hotkeys" | "ddc" | "wol" | "sync";

interface SettingsViewProps {
  onOpenWizard: () => void;
}

export function SettingsView({ onOpenWizard }: SettingsViewProps) {
  const [tab, setTab] = useState<SettingsTab>("displays");
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [report, setReport] = useState<ProbeReport | null>(null);
  const [configPath, setConfigPath] = useState("");
  const [peerToml, setPeerToml] = useState("");
  const [importText, setImportText] = useState("");
  const [saving, setSaving] = useState(false);
  const [probing, setProbing] = useState(false);
  const [recordingKey, setRecordingKey] = useState<string | null>(null);
  const [toast, setToast] = useState<HudPayload | null>(null);

  const showToast = useCallback((title: string, subtitle: string, kind = "success") => {
    setToast({ title, subtitle, kind });
    window.setTimeout(() => setToast(null), 2200);
  }, []);

  const loadData = useCallback(async (forceProbe = false) => {
    setProbing(true);
    try {
      const [cfg, probe, path, peer] = await Promise.all([
        api.getConfig(),
        forceProbe ? api.probeDisplays() : api.getCachedProbe(),
        api.getConfigPath(),
        api.exportPeerConfig(),
      ]);
      setConfig(cfg);
      setReport(probe);
      setConfigPath(path);
      setPeerToml(peer);
    } catch (err) {
      const diag = parseDiagnosticError(err);
      showToast("加载失败", diag.hint || diag.message, "error");
    } finally {
      setProbing(false);
    }
  }, [showToast]);

  useEffect(() => {
    document.body.classList.add("solid-window");
    document.body.classList.remove("transparent-window");
    loadData(false);
  }, [loadData]);

  // Shortcut recording listener
  useEffect(() => {
    if (!recordingKey) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecordingKey(null);
        return;
      }
      const combo = keyboardEventToShortcut(e);
      if (!combo) return;

      setConfig((prev) => {
        if (!prev) return prev;
        const next = structuredClone(prev);
        if (recordingKey === "primary") {
          next.hotkey.switch_target = combo;
        } else if (recordingKey.startsWith("port:")) {
          const code = Number(recordingKey.slice(5));
          next.hotkey.direct_hotkeys[code] = combo;
        }
        return next;
      });
      setRecordingKey(null);
      showToast("已录制快捷键", combo, "info");
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [recordingKey, showToast]);

  const handleSave = async (overrideCfg?: AppConfig) => {
    const toSave = overrideCfg ?? config;
    if (!toSave) return;
    setSaving(true);
    try {
      const saved = await api.saveConfig(toSave);
      setConfig(saved);
      const [peer, refreshed] = await Promise.all([
        api.exportPeerConfig(),
        api.probeDisplays().catch(() => report),
      ]);
      setPeerToml(peer);
      if (refreshed) setReport(refreshed);
      showToast("配置已保存", "全局快捷键与 DDC 参数已立即生效", "success");
    } catch (err) {
      const diag = parseDiagnosticError(err);
      showToast("保存失败", diag.message, "error");
    } finally {
      setSaving(false);
    }
  };

  const primaryDisplay: DisplayInfo | undefined = report?.displays[0];

  const updatePortSetting = (
    displayName: string,
    code: number,
    patch: { label?: string; hidden?: boolean }
  ) => {
    setConfig((prev) => {
      if (!prev) return prev;
      const next = structuredClone(prev);
      const prof = next.displays[displayName] ?? { ports: {} };
      const existing = prof.ports[code] ?? { label: `Input ${code}`, hidden: false };
      prof.ports[code] = { ...existing, ...patch };
      next.displays[displayName] = prof;
      return next;
    });
  };

  const handleImportToml = async () => {
    if (!importText.trim()) return;
    try {
      const imported = await api.importConfigToml(importText);
      setConfig(imported);
      setImportText("");
      showToast("导入成功", "已应用导入的 config.toml 并同步快捷键", "success");
      loadData(true);
    } catch (err) {
      const diag = parseDiagnosticError(err);
      showToast("导入失败", diag.message, "error");
    }
  };

  const handleTestWol = async () => {
    if (!config?.wol.mac_address.trim()) {
      showToast("请先填写 MAC 地址", "格式示例: A0:AD:9F:C7:0B:17", "warning");
      return;
    }
    try {
      await api.sendTestWol(config.wol.mac_address, config.wol.broadcast_addr);
      showToast("已发送 WOL 测试魔术包", config.wol.mac_address, "success");
    } catch (err) {
      const diag = parseDiagnosticError(err);
      showToast("WOL 发送失败", diag.message, "error");
    }
  };

  if (!config) {
    return (
      <div className="h-full flex items-center justify-center text-xs text-[var(--muted-foreground)]">
        正在加载 PortShift 配置…
      </div>
    );
  }

  const navItems: Array<{ id: SettingsTab; label: string; icon: typeof Monitor }> = [
    { id: "displays", label: "显示器与端口", icon: Monitor },
    { id: "hotkeys", label: "全局快捷键", icon: Keyboard },
    { id: "ddc", label: "DDC/CI 稳定性", icon: Sliders },
    { id: "wol", label: "局域网唤醒 (WOL)", icon: Wifi },
    { id: "sync", label: "通用与配置同步", icon: ArrowLeftRight },
  ];

  return (
    <div className="h-full flex flex-col bg-[var(--background)]">
      {/* Top Bar */}
      <header className="px-4 py-2.5 bg-[var(--sidebar)] border-b border-[var(--border)] flex items-center justify-between text-xs shrink-0">
        <div className="flex items-center gap-2">
          <div className="w-6 h-6 rounded-lg bg-[var(--primary)] text-[var(--primary-foreground)] flex items-center justify-center font-bold text-[11px]">
            ⇄
          </div>
          <span className="font-semibold">PortShift 设置</span>
          <span className="text-[var(--muted-foreground)] font-mono">v0.1.0</span>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={() => loadData(true)}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--card)] border border-[var(--border)] hover:border-[var(--primary)] cursor-pointer"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${probing ? "animate-spin" : ""}`} />
            刷新硬件
          </button>
          <button
            disabled={saving}
            onClick={() => handleSave()}
            className="inline-flex items-center gap-1 px-3 py-1 rounded-lg bg-[var(--primary)] text-[var(--primary-foreground)] font-medium cursor-pointer disabled:opacity-60"
          >
            <Save className="w-3.5 h-3.5" />
            {saving ? "保存中…" : "保存生效"}
          </button>
        </div>
      </header>

      <div className="flex-1 grid grid-cols-1 md:grid-cols-12 min-h-0">
        {/* Sidebar */}
        <aside className="md:col-span-3 bg-[var(--sidebar)] border-b md:border-b-0 md:border-r border-[var(--border)] p-3 flex md:flex-col gap-1 overflow-x-auto text-xs">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setTab(item.id)}
                className={`flex items-center gap-2 text-left px-3 py-2 rounded-lg transition cursor-pointer shrink-0 ${
                  active
                    ? "bg-[var(--accent)] text-[var(--foreground)] font-semibold"
                    : "text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:bg-[var(--content)]"
                }`}
              >
                <Icon className="w-4 h-4 shrink-0" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </aside>

        {/* Main Content */}
        <main className="md:col-span-9 p-5 sm:p-6 overflow-y-auto text-xs space-y-5">
          {/* TAB 1: Displays & Ports */}
          {tab === "displays" && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-sm font-semibold">显示器与端口映射</h2>
                  <p className="text-[var(--muted-foreground)] mt-0.5">
                    管理每个显示器的端口别名、托盘显示状态与默认盲切目标。
                  </p>
                </div>
                <button
                  onClick={onOpenWizard}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[var(--secondary)] border border-[var(--border)] hover:border-[var(--primary)] cursor-pointer"
                >
                  <Wand2 className="w-3.5 h-3.5" />
                  重新运行探测向导
                </button>
              </div>

              {report && report.displays.length > 0 ? (
                report.displays.map((disp) => (
                  <div
                    key={disp.id}
                    className="rounded-xl border border-[var(--border)] bg-[var(--card)] overflow-hidden"
                  >
                    <div className="px-4 py-2.5 bg-[var(--content)] border-b border-[var(--border)] flex flex-wrap items-center justify-between gap-2">
                      <span className="font-semibold">
                        显示器 #{disp.index} · {disp.name}
                      </span>
                      <span className="font-mono text-[var(--muted-foreground)]">
                        MCCS {disp.mccs_version ?? "未知"}
                        {disp.input_cap_excerpt ? ` · ${disp.input_cap_excerpt}` : ""}
                      </span>
                    </div>

                    <div className="divide-y divide-[var(--card-border)]">
                      {disp.inputs.map((port) => {
                        const custom = config.displays[disp.name]?.ports[port.code];
                        const labelVal = custom?.label ?? port.label;
                        const hiddenVal = custom?.hidden ?? port.hidden;
                        const isTarget = config.hotkey.target_input === port.code;

                        return (
                          <div
                            key={port.code}
                            className="px-4 py-2.5 grid grid-cols-12 items-center gap-2"
                          >
                            <div className="col-span-2 font-mono text-[var(--muted-foreground)]">
                              {port.code} ({port.hex})
                            </div>
                            <div className="col-span-5">
                              <input
                                type="text"
                                value={labelVal}
                                onChange={(e) =>
                                  updatePortSetting(disp.name, port.code, {
                                    label: e.target.value,
                                  })
                                }
                                className="w-full px-2 py-1 rounded-md bg-[var(--content)] border border-[var(--border)] text-xs text-[var(--foreground)]"
                              />
                            </div>
                            <div className="col-span-3 flex items-center gap-1.5">
                              {port.is_current ? (
                                <span className="px-2 py-0.5 rounded-full bg-[var(--secondary)] text-[var(--foreground)]">
                                  本机接口
                                </span>
                              ) : (
                                <button
                                  onClick={() =>
                                    setConfig((prev) =>
                                      prev
                                        ? {
                                            ...prev,
                                            hotkey: {
                                              ...prev.hotkey,
                                              target_input: port.code,
                                            },
                                          }
                                        : prev
                                    )
                                  }
                                  className={`px-2 py-0.5 rounded-full cursor-pointer transition ${
                                    isTarget
                                      ? "bg-[var(--primary)] text-[var(--primary-foreground)]"
                                      : "bg-[var(--content)] border border-[var(--border)] text-[var(--muted-foreground)] hover:border-[var(--primary)]"
                                  }`}
                                >
                                  {isTarget ? "默认盲切目标" : "设为盲切目标"}
                                </button>
                              )}
                            </div>
                            <label className="col-span-2 flex items-center justify-end gap-1.5 text-[var(--muted-foreground)] cursor-pointer">
                              <input
                                type="checkbox"
                                checked={!hiddenVal}
                                onChange={(e) =>
                                  updatePortSetting(disp.name, port.code, {
                                    hidden: !e.target.checked,
                                  })
                                }
                                className="accent-[var(--primary)]"
                              />
                              <span>显示</span>
                            </label>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                ))
              ) : (
                <div className="p-6 rounded-xl bg-[var(--content)] border border-[var(--border)] text-center text-[var(--muted-foreground)]">
                  未检测到支持 DDC/CI 的外接显示器，请确认连线后点击右上角“刷新硬件”。
                </div>
              )}
            </div>
          )}

          {/* TAB 2: Global Hotkeys */}
          {tab === "hotkeys" && (
            <div className="space-y-4">
              <div>
                <h2 className="text-sm font-semibold">全局快捷键</h2>
                <p className="text-[var(--muted-foreground)] mt-0.5">
                  支持对称一键盲切与单接口直达，点击右侧快捷键即可重新录制。
                </p>
              </div>

              <div className="space-y-2.5">
                <div className="p-3.5 rounded-xl bg-[var(--card)] border border-[var(--border)] flex items-center justify-between gap-3">
                  <div>
                    <div className="font-semibold">一键切往对端主机（推荐）</div>
                    <div className="text-[var(--muted-foreground)] mt-0.5">
                      当前本机触发时切往目标接口：
                      <span className="font-mono text-[var(--foreground)]">
                        {config.hotkey.target_input ?? "未设置"}
                      </span>
                    </div>
                  </div>
                  <button
                    onClick={() =>
                      setRecordingKey((k) => (k === "primary" ? null : "primary"))
                    }
                    className={`px-2.5 py-1 rounded-lg border cursor-pointer ${
                      recordingKey === "primary"
                        ? "border-[var(--primary)] bg-[var(--accent)] text-[var(--primary)]"
                        : "border-transparent"
                    }`}
                  >
                    {recordingKey === "primary" ? (
                      "按下组合键…"
                    ) : (
                      <span className="keycap">
                        {formatShortcutForOs(config.hotkey.switch_target, report?.os)}
                      </span>
                    )}
                  </button>
                </div>

                {primaryDisplay?.inputs.map((port) => {
                  const directKey = config.hotkey.direct_hotkeys[port.code] ?? "";
                  const recId = `port:${port.code}`;
                  return (
                    <div
                      key={port.code}
                      className="p-3.5 rounded-xl bg-[var(--card)] border border-[var(--border)] flex items-center justify-between gap-3"
                    >
                      <div>
                        <div className="font-semibold">
                          直达接口 · {port.label} ({port.code})
                        </div>
                        <div className="text-[var(--muted-foreground)] mt-0.5">
                          可选单向直达热键（VCP 0x60 → {port.hex}）
                        </div>
                      </div>
                      <div className="flex items-center gap-2">
                        {directKey && (
                          <button
                            onClick={() =>
                              setConfig((prev) => {
                                if (!prev) return prev;
                                const next = structuredClone(prev);
                                delete next.hotkey.direct_hotkeys[port.code];
                                return next;
                              })
                            }
                            className="text-[11px] text-[var(--muted-foreground)] hover:text-[var(--error)] cursor-pointer"
                          >
                            清除
                          </button>
                        )}
                        <button
                          onClick={() =>
                            setRecordingKey((k) => (k === recId ? null : recId))
                          }
                          className="cursor-pointer"
                        >
                          {recordingKey === recId ? (
                            <span className="px-2 py-0.5 rounded bg-[var(--accent)] text-[var(--primary)] border border-[var(--primary)]">
                              按下组合键…
                            </span>
                          ) : (
                            <span className="keycap">
                              {directKey
                                ? formatShortcutForOs(directKey, report?.os)
                                : "点击录制"}
                            </span>
                          )}
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {/* TAB 3: DDC/CI Stability */}
          {tab === "ddc" && (
            <div className="space-y-4">
              <div>
                <h2 className="text-sm font-semibold">DDC/CI 通信与稳定性</h2>
                <p className="text-[var(--muted-foreground)] mt-0.5">
                  针对 MiniLED、高刷屏及 HDR 场景优化 I2C 读写可靠性。
                </p>
              </div>

              <div className="p-4 rounded-xl bg-[var(--card)] border border-[var(--border)] space-y-4">
                <div className="space-y-1.5">
                  <div className="flex justify-between">
                    <span className="font-medium">DDC 读取等待延迟 (read_wait_ms)</span>
                    <span className="font-mono">{config.display.read_wait_ms} ms</span>
                  </div>
                  <input
                    type="range"
                    min={40}
                    max={300}
                    step={10}
                    value={config.display.read_wait_ms}
                    onChange={(e) =>
                      setConfig({
                        ...config,
                        display: {
                          ...config.display,
                          read_wait_ms: Number(e.target.value),
                        },
                      })
                    }
                    className="w-full accent-[var(--primary)]"
                  />
                  <p className="text-[var(--muted-foreground)]">
                    Apple Silicon 外接高刷显示器建议 100–200ms，过低可能导致读回超时。
                  </p>
                </div>

                <div className="flex items-center justify-between pt-3 border-t border-[var(--card-border)]">
                  <div>
                    <div className="font-medium">写入失败自动重试次数</div>
                    <div className="text-[var(--muted-foreground)]">
                      解决开启 HDR 或刚唤醒时偶发 I2C 丢包
                    </div>
                  </div>
                  <select
                    value={config.display.retry_count}
                    onChange={(e) =>
                      setConfig({
                        ...config,
                        display: {
                          ...config.display,
                          retry_count: Number(e.target.value),
                        },
                      })
                    }
                    className="px-2.5 py-1 rounded-lg bg-[var(--content)] border border-[var(--border)] text-xs"
                  >
                    <option value={1}>1 次（不重试）</option>
                    <option value={2}>2 次</option>
                    <option value={3}>3 次（推荐）</option>
                    <option value={5}>5 次</option>
                  </select>
                </div>

                <div className="flex items-center justify-between pt-3 border-t border-[var(--card-border)]">
                  <div>
                    <div className="font-medium">切屏后显示轻量 HUD 浮层</div>
                    <div className="text-[var(--muted-foreground)]">
                      确认指令已发出，约 1.8 秒后自动消失
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    checked={config.general.show_hud}
                    onChange={(e) =>
                      setConfig({
                        ...config,
                        general: { ...config.general, show_hud: e.target.checked },
                      })
                    }
                    className="accent-[var(--primary)] cursor-pointer"
                  />
                </div>
              </div>

              {primaryDisplay?.raw_capabilities && (
                <div className="p-4 rounded-xl bg-[var(--card)] border border-[var(--border)] space-y-2">
                  <div className="font-medium">固件原始 Capabilities (VCP 0xF3)</div>
                  <pre className="p-2.5 rounded-lg bg-[var(--content)] border border-[var(--border)] font-mono text-[11px] whitespace-pre-wrap break-all select-text text-[var(--code-foreground)]">
                    {primaryDisplay.raw_capabilities}
                  </pre>
                </div>
              )}
            </div>
          )}

          {/* TAB 4: WOL */}
          {tab === "wol" && (
            <div className="space-y-4">
              <div>
                <h2 className="text-sm font-semibold">局域网唤醒（Wake-on-LAN）联动</h2>
                <p className="text-[var(--muted-foreground)] mt-0.5">
                  当目标主机处于休眠待机状态时，切屏前自动发送 UDP 魔术包唤醒，避免切过去黑屏。
                </p>
              </div>

              <div className="p-4 rounded-xl bg-[var(--card)] border border-[var(--border)] space-y-4">
                <label className="flex items-center justify-between cursor-pointer">
                  <span className="font-semibold">切往默认对端主机时自动发送 WOL 唤醒</span>
                  <input
                    type="checkbox"
                    checked={config.wol.enabled}
                    onChange={(e) =>
                      setConfig({
                        ...config,
                        wol: { ...config.wol, enabled: e.target.checked },
                      })
                    }
                    className="accent-[var(--primary)]"
                  />
                </label>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-2 border-t border-[var(--card-border)]">
                  <label className="space-y-1">
                    <span className="text-[var(--muted-foreground)] block">目标主机 MAC 地址</span>
                    <input
                      type="text"
                      placeholder="A0:AD:9F:C7:0B:17"
                      value={config.wol.mac_address}
                      onChange={(e) =>
                        setConfig({
                          ...config,
                          wol: { ...config.wol, mac_address: e.target.value },
                        })
                      }
                      className="w-full px-2.5 py-1.5 rounded-lg bg-[var(--content)] border border-[var(--border)] font-mono text-xs"
                    />
                  </label>

                  <label className="space-y-1">
                    <span className="text-[var(--muted-foreground)] block">UDP 广播地址</span>
                    <input
                      type="text"
                      placeholder="255.255.255.255:9"
                      value={config.wol.broadcast_addr}
                      onChange={(e) =>
                        setConfig({
                          ...config,
                          wol: { ...config.wol, broadcast_addr: e.target.value },
                        })
                      }
                      className="w-full px-2.5 py-1.5 rounded-lg bg-[var(--content)] border border-[var(--border)] font-mono text-xs"
                    />
                  </label>

                  <label className="space-y-1">
                    <span className="text-[var(--muted-foreground)] block">唤醒后延迟切屏时间</span>
                    <select
                      value={config.wol.delay_ms}
                      onChange={(e) =>
                        setConfig({
                          ...config,
                          wol: { ...config.wol, delay_ms: Number(e.target.value) },
                        })
                      }
                      className="w-full px-2.5 py-1.5 rounded-lg bg-[var(--content)] border border-[var(--border)] text-xs"
                    >
                      <option value={0}>立即切屏 (0s)</option>
                      <option value={1000}>延迟 1 秒</option>
                      <option value={2000}>延迟 2 秒（推荐）</option>
                      <option value={4000}>延迟 4 秒</option>
                    </select>
                  </label>
                </div>

                <div className="pt-1">
                  <button
                    onClick={handleTestWol}
                    className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[var(--secondary)] border border-[var(--border)] hover:border-[var(--primary)] cursor-pointer"
                  >
                    <Send className="w-3.5 h-3.5" />
                    发送测试唤醒包
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* TAB 5: General & Config Sync */}
          {tab === "sync" && (
            <div className="space-y-4">
              <div>
                <h2 className="text-sm font-semibold">通用设置与双端配置同步</h2>
                <p className="text-[var(--muted-foreground)] mt-0.5">
                  统一 TOML 格式，方便在 macOS 与 Windows 间一键同步端口别名与对称热键。
                </p>
              </div>

              <div className="p-4 rounded-xl bg-[var(--card)] border border-[var(--border)] space-y-3">
                <label className="flex items-center justify-between cursor-pointer">
                  <div>
                    <div className="font-medium">登录时自动启动 PortShift</div>
                    <div className="text-[var(--muted-foreground)]">
                      静默驻留托盘，开机后直接可用全局快捷键
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    checked={config.general.autostart}
                    onChange={(e) =>
                      setConfig({
                        ...config,
                        general: { ...config.general, autostart: e.target.checked },
                      })
                    }
                    className="accent-[var(--primary)]"
                  />
                </label>

                <div className="pt-2 border-t border-[var(--card-border)] flex items-center justify-between gap-2">
                  <span className="text-[var(--muted-foreground)]">配置文件路径</span>
                  <code className="font-mono text-[11px] px-2 py-0.5 rounded bg-[var(--content)] border border-[var(--border)] select-text">
                    {configPath}
                  </code>
                </div>
              </div>

              {/* Export Peer TOML */}
              <div className="p-4 rounded-xl bg-[var(--card)] border border-[var(--border)] space-y-2.5">
                <div className="flex items-center justify-between">
                  <span className="font-semibold">导出对端主机对称配置 (自动互换目标接口)</span>
                  <button
                    onClick={async () => {
                      await navigator.clipboard.writeText(peerToml);
                      showToast("已复制对端 config.toml", "到另一台电脑粘贴导入即可", "success");
                    }}
                    className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--secondary)] border border-[var(--border)] hover:border-[var(--primary)] cursor-pointer"
                  >
                    <Copy className="w-3.5 h-3.5" />
                    复制配置
                  </button>
                </div>
                <pre className="p-2.5 rounded-lg bg-[var(--content)] border border-[var(--border)] font-mono text-[11px] overflow-x-auto max-h-40 select-text">
                  {peerToml}
                </pre>
              </div>

              {/* Import TOML */}
              <div className="p-4 rounded-xl bg-[var(--card)] border border-[var(--border)] space-y-2.5">
                <div className="font-semibold">粘贴导入 config.toml</div>
                <textarea
                  rows={4}
                  value={importText}
                  onChange={(e) => setImportText(e.target.value)}
                  placeholder="在此粘贴另一台电脑导出的 TOML 配置内容…"
                  className="w-full p-2.5 rounded-lg bg-[var(--content)] border border-[var(--border)] font-mono text-[11px] resize-y"
                />
                <button
                  disabled={!importText.trim()}
                  onClick={handleImportToml}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[var(--primary)] text-[var(--primary-foreground)] font-medium cursor-pointer disabled:opacity-50"
                >
                  <Upload className="w-3.5 h-3.5" />
                  校验并导入配置
                </button>
              </div>
            </div>
          )}
        </main>
      </div>

      {toast && (
        <div className="fixed bottom-5 left-1/2 -translate-x-1/2 z-50">
          <HudBanner payload={toast} />
        </div>
      )}
    </div>
  );
}

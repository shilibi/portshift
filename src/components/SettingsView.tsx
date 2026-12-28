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
  AlertTriangle,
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

type RecordingTarget =
  | { kind: "primary" }
  | {
      kind: "port";
      displayKey: string;
      displayName: string;
      code: number;
      isPrimary: boolean;
      fallbackLabel: string;
      fallbackHidden: boolean;
    };

function hasDuplicateDisplayName(disp: DisplayInfo, allDisplays: DisplayInfo[]): boolean {
  return allDisplays.filter((d) => d.name === disp.name).length > 1;
}

function getDisplayProfileKey(
  disp: DisplayInfo,
  allDisplays: DisplayInfo[],
  cfg: AppConfig
): string {
  if (cfg.displays[disp.id]) return disp.id;
  if (hasDuplicateDisplayName(disp, allDisplays)) return disp.id;
  return disp.name;
}

function getPrimaryDisplayIndex(displays: DisplayInfo[], cfg: AppConfig): number {
  const pref = cfg.display.model?.trim().toLowerCase();
  if (pref) {
    const matched = displays.findIndex(
      (d) => d.id.toLowerCase() === pref || d.name.toLowerCase().includes(pref)
    );
    if (matched >= 0) return matched;
  }
  return 0;
}

function getPortCustom(
  disp: DisplayInfo,
  allDisplays: DisplayInfo[],
  cfg: AppConfig,
  code: number
) {
  const key = getDisplayProfileKey(disp, allDisplays, cfg);
  return (
    cfg.displays[key]?.ports[code] ??
    cfg.displays[disp.id]?.ports[code] ??
    cfg.displays[disp.name]?.ports[code]
  );
}

function getEffectivePortHotkey(
  disp: DisplayInfo,
  isPrimary: boolean,
  allDisplays: DisplayInfo[],
  cfg: AppConfig,
  code: number
): string {
  const perDisplay = getPortCustom(disp, allDisplays, cfg, code)?.hotkey?.trim();
  if (perDisplay) return perDisplay;
  if (isPrimary) {
    const legacy = cfg.hotkey.direct_hotkeys[code]?.trim();
    if (legacy) return legacy;
  }
  return "";
}

function normalizeShortcutKey(shortcut: string): string {
  return shortcut.trim().toLowerCase();
}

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
  const [recordingTarget, setRecordingTarget] = useState<RecordingTarget | null>(null);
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
    if (!recordingTarget) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecordingTarget(null);
        return;
      }
      const combo = keyboardEventToShortcut(e);
      if (!combo) return;

      let conflictOwner: string | null = null;
      setConfig((prev) => {
        if (!prev) return prev;
        const next = structuredClone(prev);
        const normCombo = normalizeShortcutKey(combo);
        const displays = report?.displays ?? [];
        const primaryIdx = getPrimaryDisplayIndex(displays, next);

        // Detect conflicts against primary and other per-display port shortcuts
        if (
          recordingTarget.kind !== "primary" &&
          next.hotkey.target_input !== null &&
          normalizeShortcutKey(next.hotkey.switch_target) === normCombo
        ) {
          conflictOwner = "一键切往对端主机";
        }
        if (!conflictOwner) {
          for (let i = 0; i < displays.length; i += 1) {
            const d = displays[i];
            const dKey = getDisplayProfileKey(d, displays, next);
            for (const p of d.inputs) {
              if (
                recordingTarget.kind === "port" &&
                recordingTarget.displayKey === dKey &&
                recordingTarget.code === p.code
              ) {
                continue;
              }
              const existing = getEffectivePortHotkey(
                d,
                i === primaryIdx,
                displays,
                next,
                p.code
              );
              if (existing && normalizeShortcutKey(existing) === normCombo) {
                const label = getPortCustom(d, displays, next, p.code)?.label || p.label;
                conflictOwner = `显示器 #${d.index} (${d.name}) · ${label}`;
                break;
              }
            }
            if (conflictOwner) break;
          }
        }

        if (recordingTarget.kind === "primary") {
          next.hotkey.switch_target = combo;
        } else {
          const prof = next.displays[recordingTarget.displayKey] ?? { ports: {} };
          const existing = prof.ports[recordingTarget.code] ?? {
            label: recordingTarget.fallbackLabel,
            hidden: recordingTarget.fallbackHidden,
          };
          prof.ports[recordingTarget.code] = { ...existing, hotkey: combo };
          next.displays[recordingTarget.displayKey] = prof;
          // Migrate legacy top-level direct_hotkeys entry for primary display to avoid duplicates
          if (recordingTarget.isPrimary && next.hotkey.direct_hotkeys[recordingTarget.code]) {
            delete next.hotkey.direct_hotkeys[recordingTarget.code];
          }
        }
        return next;
      });
      setRecordingTarget(null);
      if (conflictOwner) {
        showToast(
          "快捷键存在冲突",
          `${combo} 已绑定到 ${conflictOwner}，请更换或清除原绑定`,
          "warning"
        );
      } else {
        showToast("已录制快捷键", combo, "info");
      }
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [recordingTarget, report, showToast]);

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

  const displaysList: DisplayInfo[] = report?.displays ?? [];
  const primaryDisplayIdx = config ? getPrimaryDisplayIndex(displaysList, config) : 0;
  const primaryDisplay: DisplayInfo | undefined = displaysList[primaryDisplayIdx] ?? displaysList[0];

  const updatePortSetting = (
    displayKey: string,
    code: number,
    patch: { label?: string; hidden?: boolean; hotkey?: string | null },
    fallback?: { label: string; hidden: boolean }
  ) => {
    setConfig((prev) => {
      if (!prev) return prev;
      const next = structuredClone(prev);
      const prof = next.displays[displayKey] ?? { ports: {} };
      const existing = prof.ports[code] ?? {
        label: fallback?.label ?? `Input ${code}`,
        hidden: fallback?.hidden ?? false,
      };
      const updated = { ...existing, ...patch };
      if (!updated.hotkey) {
        delete updated.hotkey;
      }
      prof.ports[code] = updated;
      next.displays[displayKey] = prof;
      return next;
    });
  };

  const clearPortHotkey = (displayKey: string, code: number, isPrimary: boolean) => {
    setConfig((prev) => {
      if (!prev) return prev;
      const next = structuredClone(prev);
      const prof = next.displays[displayKey];
      if (prof?.ports[code]) {
        delete prof.ports[code].hotkey;
      }
      if (isPrimary && next.hotkey.direct_hotkeys[code]) {
        delete next.hotkey.direct_hotkeys[code];
      }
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
          <span className="text-[var(--muted-foreground)] font-mono">v0.2.0</span>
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
                report.displays.map((disp, dispIdx) => {
                  const profileKey = getDisplayProfileKey(disp, report.displays, config);
                  const isPrimary = dispIdx === primaryDisplayIdx;
                  const duplicateName = hasDuplicateDisplayName(disp, report.displays);
                  return (
                    <div
                      key={disp.id}
                      className="rounded-xl border border-[var(--border)] bg-[var(--card)] overflow-hidden"
                    >
                      <div className="px-4 py-2.5 bg-[var(--content)] border-b border-[var(--border)] flex flex-wrap items-center justify-between gap-2">
                        <span className="font-semibold">
                          显示器 #{disp.index} · {disp.name}
                          {duplicateName ? ` (${disp.id})` : ""}
                        </span>
                        <span className="font-mono text-[var(--muted-foreground)]">
                          MCCS {disp.mccs_version ?? "未知"}
                          {disp.input_cap_excerpt ? ` · ${disp.input_cap_excerpt}` : ""}
                        </span>
                      </div>

                      <div className="divide-y divide-[var(--card-border)]">
                        {disp.inputs.map((port) => {
                          const custom = getPortCustom(disp, report.displays, config, port.code);
                          const labelVal = custom?.label ?? port.label;
                          const hiddenVal = custom?.hidden ?? port.hidden;
                          const isTarget = isPrimary && config.hotkey.target_input === port.code;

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
                                    updatePortSetting(
                                      profileKey,
                                      port.code,
                                      { label: e.target.value },
                                      { label: port.label, hidden: port.hidden }
                                    )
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
                                              display: {
                                                ...prev.display,
                                                model: profileKey,
                                              },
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
                                    updatePortSetting(
                                      profileKey,
                                      port.code,
                                      { hidden: !e.target.checked },
                                      { label: port.label, hidden: port.hidden }
                                    )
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
                  );
                })
              ) : (
                <div className="p-6 rounded-xl bg-[var(--content)] border border-[var(--border)] text-center text-[var(--muted-foreground)]">
                  未检测到支持 DDC/CI 的外接显示器，请确认连线后点击右上角“刷新硬件”。
                </div>
              )}
            </div>
          )}

          {/* TAB 2: Global Hotkeys */}
          {tab === "hotkeys" && (() => {
            // Count occurrences of each normalized shortcut to flag conflicts inline
            const shortcutCounts = new Map<string, number>();
            const addShortcutCount = (raw: string) => {
              const norm = normalizeShortcutKey(raw);
              if (!norm) return;
              shortcutCounts.set(norm, (shortcutCounts.get(norm) ?? 0) + 1);
            };
            if (config.hotkey.target_input !== null && config.hotkey.switch_target.trim()) {
              addShortcutCount(config.hotkey.switch_target);
            }
            displaysList.forEach((disp, idx) => {
              const isPrimary = idx === primaryDisplayIdx;
              disp.inputs.forEach((port) => {
                const hk = getEffectivePortHotkey(disp, isPrimary, displaysList, config, port.code);
                if (hk) addShortcutCount(hk);
              });
            });

            const primaryConflict =
              config.hotkey.target_input !== null &&
              (shortcutCounts.get(normalizeShortcutKey(config.hotkey.switch_target)) ?? 0) > 1;

            return (
              <div className="space-y-4">
                <div>
                  <h2 className="text-sm font-semibold">全局快捷键</h2>
                  <p className="text-[var(--muted-foreground)] mt-0.5">
                    支持对称一键盲切，以及按显示器为每个输入源绑定独立直达热键。点击右侧按钮即可录制，完成后请点击右上角“保存生效”。
                  </p>
                </div>

                {/* Primary blind-switch shortcut */}
                <div className="p-3.5 rounded-xl bg-[var(--card)] border border-[var(--border)] flex items-center justify-between gap-3">
                  <div>
                    <div className="font-semibold flex items-center gap-2">
                      <span>一键切往对端主机（主快捷键）</span>
                      {primaryConflict && (
                        <span className="inline-flex items-center gap-1 text-[11px] text-[var(--warning)] font-normal">
                          <AlertTriangle className="w-3 h-3" />
                          快捷键冲突
                        </span>
                      )}
                    </div>
                    <div className="text-[var(--muted-foreground)] mt-0.5">
                      {primaryDisplay ? `目标显示器：${primaryDisplay.name} · ` : ""}
                      目标接口：
                      <span className="font-mono text-[var(--foreground)]">
                        {config.hotkey.target_input ?? "未设置"}
                      </span>
                    </div>
                  </div>
                  <button
                    onClick={() =>
                      setRecordingTarget((cur) =>
                        cur?.kind === "primary" ? null : { kind: "primary" }
                      )
                    }
                    className={`px-2.5 py-1 rounded-lg border cursor-pointer shrink-0 ${
                      recordingTarget?.kind === "primary"
                        ? "border-[var(--primary)] bg-[var(--accent)] text-[var(--primary)]"
                        : "border-transparent"
                    }`}
                  >
                    {recordingTarget?.kind === "primary" ? (
                      "按下组合键…"
                    ) : (
                      <span className="keycap">
                        {formatShortcutForOs(config.hotkey.switch_target, report?.os)}
                      </span>
                    )}
                  </button>
                </div>

                {/* Per-display per-input direct hotkeys */}
                {displaysList.length > 0 ? (
                  displaysList.map((disp, dispIdx) => {
                    const profileKey = getDisplayProfileKey(disp, displaysList, config);
                    const isPrimary = dispIdx === primaryDisplayIdx;
                    const duplicateName = hasDuplicateDisplayName(disp, displaysList);

                    return (
                      <div
                        key={disp.id}
                        className="rounded-xl border border-[var(--border)] bg-[var(--card)] overflow-hidden"
                      >
                        <div className="px-4 py-2.5 bg-[var(--content)] border-b border-[var(--border)] flex flex-wrap items-center justify-between gap-2">
                          <span className="font-semibold">
                            显示器 #{disp.index} · {disp.name}
                            {duplicateName ? ` (${disp.id})` : ""}
                          </span>
                          <span className="text-[11px] text-[var(--muted-foreground)] font-mono">
                            {disp.inputs.length} 个输入源
                          </span>
                        </div>

                        <div className="divide-y divide-[var(--card-border)]">
                          {disp.inputs.map((port) => {
                            const custom = getPortCustom(disp, displaysList, config, port.code);
                            const labelVal = custom?.label || port.label;
                            const directKey = getEffectivePortHotkey(
                              disp,
                              isPrimary,
                              displaysList,
                              config,
                              port.code
                            );
                            const isRecordingThis =
                              recordingTarget?.kind === "port" &&
                              recordingTarget.displayKey === profileKey &&
                              recordingTarget.code === port.code;
                            const hasConflict =
                              !!directKey &&
                              (shortcutCounts.get(normalizeShortcutKey(directKey)) ?? 0) > 1;

                            return (
                              <div
                                key={port.code}
                                className="px-4 py-3 flex items-center justify-between gap-3"
                              >
                                <div className="min-w-0">
                                  <div className="font-semibold flex items-center gap-2 flex-wrap">
                                    <span>{labelVal}</span>
                                    <span className="font-mono text-[11px] text-[var(--muted-foreground)] font-normal">
                                      {port.code} ({port.hex})
                                    </span>
                                    {port.is_current && (
                                      <span className="px-1.5 py-0.5 text-[10px] rounded-full bg-[var(--secondary)] text-[var(--foreground)] font-normal">
                                        当前
                                      </span>
                                    )}
                                    {hasConflict && (
                                      <span className="inline-flex items-center gap-1 text-[11px] text-[var(--warning)] font-normal">
                                        <AlertTriangle className="w-3 h-3" />
                                        冲突
                                      </span>
                                    )}
                                  </div>
                                  <div className="text-[var(--muted-foreground)] mt-0.5">
                                    直达该显示器此输入源（VCP 0x60 → {port.hex}）
                                  </div>
                                </div>

                                <div className="flex items-center gap-2 shrink-0">
                                  {directKey && (
                                    <button
                                      onClick={() =>
                                        clearPortHotkey(profileKey, port.code, isPrimary)
                                      }
                                      className="text-[11px] text-[var(--muted-foreground)] hover:text-[var(--error)] cursor-pointer"
                                    >
                                      清除
                                    </button>
                                  )}
                                  <button
                                    onClick={() =>
                                      setRecordingTarget((cur) =>
                                        cur?.kind === "port" &&
                                        cur.displayKey === profileKey &&
                                        cur.code === port.code
                                          ? null
                                          : {
                                              kind: "port",
                                              displayKey: profileKey,
                                              displayName: disp.name,
                                              code: port.code,
                                              isPrimary,
                                              fallbackLabel: port.label,
                                              fallbackHidden: port.hidden,
                                            }
                                      )
                                    }
                                    className="cursor-pointer"
                                  >
                                    {isRecordingThis ? (
                                      <span className="px-2 py-0.5 rounded bg-[var(--accent)] text-[var(--primary)] border border-[var(--primary)]">
                                        按下组合键…
                                      </span>
                                    ) : (
                                      <span
                                        className={`keycap ${
                                          hasConflict ? "border-[var(--warning)] text-[var(--warning)]" : ""
                                        }`}
                                      >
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
                    );
                  })
                ) : (
                  <div className="p-6 rounded-xl bg-[var(--content)] border border-[var(--border)] text-center text-[var(--muted-foreground)]">
                    未检测到外接显示器，请先连接显示器并点击右上角“刷新硬件”。
                  </div>
                )}
              </div>
            );
          })()}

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

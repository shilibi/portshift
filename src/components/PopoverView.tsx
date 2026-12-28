import { useCallback, useEffect, useRef, useState } from "react";
import { RefreshCw, Settings, Power, Eye, EyeOff, AlertTriangle } from "lucide-react";
import { api } from "../lib/api";
import { formatShortcutForOs, isMacOs, parseDiagnosticError } from "../lib/platform";
import type { AppConfig, DisplayInfo, HudPayload, ProbeReport } from "../types/portshift";
import { HudBanner } from "./HudToast";

export function PopoverView() {
  const [report, setReport] = useState<ProbeReport | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [selectedDisplayIdx, setSelectedDisplayIdx] = useState(0);
  const [showUnused, setShowUnused] = useState(false);
  const [brightness, setBrightness] = useState<number>(50);
  const [loading, setLoading] = useState(true);
  const [switchingCode, setSwitchingCode] = useState<number | null>(null);
  const [localToast, setLocalToast] = useState<HudPayload | null>(null);
  const [errorMsg, setErrorMsg] = useState<{ message: string; hint?: string } | null>(null);

  const brightnessTimer = useRef<number | null>(null);
  const toastTimer = useRef<number | null>(null);

  const flashToast = useCallback((title: string, subtitle: string, kind = "success") => {
    setLocalToast({ title, subtitle, kind });
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setLocalToast(null), 1800);
  }, []);

  const refresh = useCallback(async (forceProbe = false) => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const [cfg, probe] = await Promise.all([
        api.getConfig(),
        forceProbe ? api.probeDisplays() : api.getCachedProbe(),
      ]);
      setConfig(cfg);
      setShowUnused(cfg.general.show_unused_ports);
      setReport(probe);
      const disp = probe.displays[0];
      if (disp?.brightness) {
        setBrightness(disp.brightness.current);
      }
    } catch (err) {
      setErrorMsg(parseDiagnosticError(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    document.body.classList.add("transparent-window");
    document.body.classList.remove("solid-window");
    refresh(false);

    const unlisteners: Array<() => void> = [];
    api.onProbeUpdated((next) => {
      setReport(next);
      if (next.displays[0]?.brightness) {
        setBrightness(next.displays[0].brightness.current);
      }
    }).then((fn) => unlisteners.push(fn));

    api.onConfigUpdated((nextCfg) => {
      setConfig(nextCfg);
      setShowUnused(nextCfg.general.show_unused_ports);
    }).then((fn) => unlisteners.push(fn));

    api.onPopoverOpened(() => {
      refresh(false);
    }).then((fn) => unlisteners.push(fn));

    return () => {
      unlisteners.forEach((fn) => fn());
    };
  }, [refresh]);

  const safeDisplayIdx =
    report && report.displays.length > 0
      ? Math.min(selectedDisplayIdx, report.displays.length - 1)
      : 0;
  const activeDisplay: DisplayInfo | undefined = report?.displays[safeDisplayIdx];
  const mac = isMacOs(report?.os);

  const visibleInputs = activeDisplay
    ? activeDisplay.inputs.filter((p) => showUnused || !p.hidden || p.is_current)
    : [];

  const hiddenCount = activeDisplay
    ? activeDisplay.inputs.filter((p) => p.hidden && !p.is_current).length
    : 0;

  const handleSwitch = async (code: number) => {
    if (!activeDisplay || switchingCode !== null) return;
    setSwitchingCode(code);
    try {
      const res = await api.switchInput(activeDisplay.id, code, true);
      flashToast(
        `正在切往 ${res.target_label}`,
        `VCP 0x60 → ${res.target_code} (${res.target_hex})${res.wol_sent ? " · 含 WOL" : ""}`,
        "success"
      );
      setReport((prev) => {
        if (!prev) return prev;
        return {
          ...prev,
          displays: prev.displays.map((d) =>
            d.id !== activeDisplay.id
              ? d
              : {
                  ...d,
                  current_input: code,
                  inputs: d.inputs.map((inp) => ({
                    ...inp,
                    is_current: inp.code === code,
                  })),
                }
          ),
        };
      });
    } catch (err) {
      const diag = parseDiagnosticError(err);
      flashToast("切屏失败", diag.hint || diag.message, "error");
    } finally {
      setSwitchingCode(null);
    }
  };

  const handleBrightnessChange = (val: number) => {
    setBrightness(val);
    if (brightnessTimer.current) window.clearTimeout(brightnessTimer.current);
    brightnessTimer.current = window.setTimeout(async () => {
      if (!activeDisplay) return;
      try {
        await api.setBrightness(activeDisplay.id, val);
      } catch (err) {
        const diag = parseDiagnosticError(err);
        flashToast("亮度调节失败", diag.message, "warning");
      }
    }, 90);
  };

  return (
    <div className="w-full h-full p-1 flex flex-col">
      <div
        className={`flex-1 flex flex-col justify-between bg-[var(--card)] border border-[var(--border)] shadow-xl p-3.5 space-y-3 overflow-y-auto ${
          mac ? "rounded-2xl" : "rounded-xl"
        }`}
      >
        {/* Top Monitor Header */}
        <div className="space-y-3">
          <div className="flex items-start justify-between gap-2 pb-2.5 border-b border-[var(--card-border)]">
            <div className="min-w-0">
              <div className="flex items-center gap-1.5">
                <span
                  className={`w-2 h-2 rounded-full shrink-0 ${
                    loading
                      ? "bg-[var(--warning)] animate-pulse"
                      : activeDisplay?.ddc_ok
                        ? "bg-[var(--success)]"
                        : "bg-[var(--error)]"
                  }`}
                />
                <span className="text-sm font-semibold truncate">
                  {loading
                    ? "正在探测显示器…"
                    : activeDisplay?.name ?? "未检测到外接显示器"}
                </span>
              </div>
              <div className="text-xs text-[var(--muted-foreground)] mt-0.5 truncate">
                {activeDisplay
                  ? `${activeDisplay.backend} · ${activeDisplay.ddc_ok ? "DDC/CI 正常" : "DDC 不可达"} (${activeDisplay.probe_latency_ms}ms)`
                  : "请检查外接显示器连线与 DDC/CI 开关"}
              </div>
            </div>
            <span className="text-xs px-2 py-0.5 rounded-md bg-[var(--secondary)] text-[var(--secondary-foreground)] shrink-0">
              本机: {config?.general.local_host_label ?? (mac ? "Mac" : "Win")}
            </span>
          </div>

          {/* Multi-monitor switcher pills if >1 display */}
          {report && report.displays.length > 1 && (
            <div className="flex items-center gap-1 overflow-x-auto pb-0.5">
              {report.displays.map((d, idx) => (
                <button
                  key={d.id}
                  onClick={() => {
                    setSelectedDisplayIdx(idx);
                    if (d.brightness) setBrightness(d.brightness.current);
                  }}
                  className={`text-[11px] px-2 py-1 rounded-md border transition cursor-pointer shrink-0 ${
                    idx === safeDisplayIdx
                      ? "bg-[var(--primary)] text-[var(--primary-foreground)] border-[var(--primary)]"
                      : "bg-[var(--content)] text-[var(--muted-foreground)] border-[var(--border)]"
                  }`}
                >
                  #{d.index} {d.name}
                </button>
              ))}
            </div>
          )}

          {/* Error state */}
          {errorMsg && (
            <div className="p-2.5 rounded-xl bg-[var(--content)] border border-[var(--error)] text-xs space-y-1">
              <div className="flex items-center gap-1.5 font-semibold text-[var(--error)]">
                <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
                <span>{errorMsg.message}</span>
              </div>
              {errorMsg.hint && (
                <p className="text-[var(--muted-foreground)] leading-relaxed">
                  {errorMsg.hint}
                </p>
              )}
            </div>
          )}

          {/* Input Source Cards */}
          {activeDisplay && (
            <div className="space-y-1.5">
              {visibleInputs.map((port) => {
                const isBusy = switchingCode === port.code;
                const primaryHotkey =
                  port.is_default_target && config?.hotkey.switch_target
                    ? config.hotkey.switch_target
                    : port.hotkey;

                return (
                  <button
                    key={port.code}
                    disabled={isBusy}
                    onClick={() => handleSwitch(port.code)}
                    className={`w-full text-left p-2.5 border transition flex items-center justify-between gap-2 cursor-pointer ${
                      mac ? "rounded-xl" : "rounded-lg"
                    } ${
                      port.is_current
                        ? "border-[var(--primary)] bg-[var(--accent)]"
                        : "border-[var(--card-border)] bg-[var(--content)] hover:border-[var(--primary)]"
                    } ${port.hidden && !port.is_current ? "opacity-75" : ""}`}
                  >
                    <div className="flex items-center gap-2.5 min-w-0">
                      <div
                        className={`w-8 h-8 flex items-center justify-center shrink-0 text-xs font-mono font-semibold bg-[var(--secondary)] text-[var(--secondary-foreground)] ${
                          mac ? "rounded-lg" : "rounded-md"
                        }`}
                      >
                        {port.badge}
                      </div>
                      <div className="min-w-0">
                        <div className="text-xs font-semibold truncate">{port.label}</div>
                        <div className="text-[11px] text-[var(--muted-foreground)] font-mono truncate">
                          VCP 0x60 → {port.code}
                          {port.is_current
                            ? " · 当前"
                            : port.wol_enabled
                              ? " · 含 WOL"
                              : port.is_default_target
                                ? " · 默认切屏"
                                : ""}
                        </div>
                      </div>
                    </div>

                    {port.is_current ? (
                      <span className="text-[11px] px-2 py-0.5 rounded-full font-medium bg-[var(--primary)] text-[var(--primary-foreground)] shrink-0">
                        当前
                      </span>
                    ) : isBusy ? (
                      <span className="text-[11px] text-[var(--primary)] font-mono shrink-0">
                        切换中…
                      </span>
                    ) : primaryHotkey ? (
                      <span className="keycap shrink-0">
                        {formatShortcutForOs(primaryHotkey, report?.os)}
                      </span>
                    ) : (
                      <span className="text-[11px] text-[var(--muted-foreground)] shrink-0">
                        点击切换
                      </span>
                    )}
                  </button>
                );
              })}

              {hiddenCount > 0 && (
                <button
                  onClick={() => setShowUnused((v) => !v)}
                  className="w-full py-1 text-[11px] text-[var(--muted-foreground)] hover:text-[var(--foreground)] flex items-center justify-center gap-1 transition cursor-pointer"
                >
                  {showUnused ? (
                    <>
                      <EyeOff className="w-3 h-3" /> 隐藏 {hiddenCount} 个未用接口
                    </>
                  ) : (
                    <>
                      <Eye className="w-3 h-3" /> 显示 {hiddenCount} 个隐藏接口
                    </>
                  )}
                </button>
              )}
            </div>
          )}

          {/* Brightness Quick Slider */}
          {activeDisplay && (
            <div className="pt-2 border-t border-[var(--card-border)] space-y-1.5">
              <div className="flex items-center justify-between text-xs">
                <span className="text-[var(--muted-foreground)]">硬件亮度 (VCP 0x10)</span>
                <span className="font-mono tabular-nums">{brightness}%</span>
              </div>
              <input
                type="range"
                min={0}
                max={100}
                value={brightness}
                onChange={(e) => handleBrightnessChange(Number(e.target.value))}
                className="w-full accent-[var(--primary)] cursor-pointer"
              />
            </div>
          )}
        </div>

        {/* Local inline toast for web preview / immediate feedback */}
        {localToast && (
          <div className="pt-1">
            <HudBanner payload={localToast} />
          </div>
        )}

        {/* Footer Actions */}
        <div className="pt-2 border-t border-[var(--card-border)] flex items-center justify-between text-xs text-[var(--muted-foreground)]">
          <button
            onClick={() => refresh(true)}
            className="inline-flex items-center gap-1 hover:text-[var(--foreground)] transition cursor-pointer"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
            <span>重新探测</span>
          </button>
          <div className="flex items-center gap-3">
            <button
              onClick={() => api.openMainWindow("settings")}
              className="inline-flex items-center gap-1 hover:text-[var(--foreground)] transition cursor-pointer"
            >
              <Settings className="w-3.5 h-3.5" />
              <span>设置…</span>
            </button>
            <button
              onClick={() => api.quitApp()}
              className="inline-flex items-center gap-1 hover:text-[var(--error)] transition cursor-pointer"
            >
              <Power className="w-3.5 h-3.5" />
              <span>退出</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

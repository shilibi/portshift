import { useCallback, useEffect, useState } from "react";
import { Check, AlertCircle, Copy, RefreshCw, Keyboard } from "lucide-react";
import { api } from "../lib/api";
import {
  isMacOs,
  keyboardEventToShortcut,
  parseDiagnosticError,
  shortcutToKeycaps,
} from "../lib/platform";
import type { AppConfig, DisplayInfo, HudPayload, ProbeReport } from "../types/portshift";
import { HudBanner } from "./HudToast";

interface WizardViewProps {
  onFinish?: () => void;
}

export function WizardView({ onFinish }: WizardViewProps) {
  const [step, setStep] = useState<1 | 2 | 3>(1);
  const [report, setReport] = useState<ProbeReport | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [peerToml, setPeerToml] = useState("");
  const [probing, setProbing] = useState(true);
  const [recordingHotkey, setRecordingHotkey] = useState(false);
  const [toast, setToast] = useState<HudPayload | null>(null);

  const showToast = useCallback((title: string, subtitle: string, kind = "success") => {
    setToast({ title, subtitle, kind });
    window.setTimeout(() => setToast(null), 2200);
  }, []);

  const loadAll = useCallback(async () => {
    setProbing(true);
    try {
      const [cfg, probe] = await Promise.all([api.getConfig(), api.probeDisplays()]);
      const updatedCfg = structuredClone(cfg);
      const disp = probe.displays[0];

      if (disp) {
        if (!updatedCfg.display.model) {
          updatedCfg.display.model = disp.name;
        }
        if (disp.current_input !== null && updatedCfg.hotkey.local_input === null) {
          updatedCfg.hotkey.local_input = disp.current_input;
        }
        if (updatedCfg.hotkey.target_input === null) {
          const alt = disp.inputs.find((p) => !p.is_current);
          if (alt) updatedCfg.hotkey.target_input = alt.code;
        }
        if (!updatedCfg.displays[disp.name]) {
          const ports: Record<number, { label: string; hidden: boolean }> = {};
          disp.inputs.forEach((p, idx) => {
            ports[p.code] = {
              label: p.label,
              hidden: !p.is_current && idx >= 2,
            };
          });
          updatedCfg.displays[disp.name] = { ports };
        }
      }

      setConfig(updatedCfg);
      setReport(probe);
    } catch (err) {
      const diag = parseDiagnosticError(err);
      showToast("硬件探测异常", diag.hint || diag.message, "error");
    } finally {
      setProbing(false);
    }
  }, [showToast]);

  useEffect(() => {
    document.body.classList.add("solid-window");
    document.body.classList.remove("transparent-window");
    loadAll();
  }, [loadAll]);

  // Update generated peer TOML preview when entering Step 3
  useEffect(() => {
    if (step === 3 && config) {
      api
        .saveConfig(config)
        .then(() => api.exportPeerConfig())
        .then(setPeerToml)
        .catch(() => {});
    }
  }, [step, config]);

  // Keyboard listener when recording primary hotkey
  useEffect(() => {
    if (!recordingHotkey || !config) return;
    const handler = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecordingHotkey(false);
        return;
      }
      const combo = keyboardEventToShortcut(e);
      if (combo) {
        setConfig((prev) =>
          prev
            ? {
                ...prev,
                hotkey: { ...prev.hotkey, switch_target: combo },
              }
            : prev
        );
        setRecordingHotkey(false);
        showToast("已更新快捷键", combo, "success");
      }
    };
    window.addEventListener("keydown", handler, true);
    return () => window.removeEventListener("keydown", handler, true);
  }, [recordingHotkey, config, showToast]);

  const primaryDisplay: DisplayInfo | undefined = report?.displays[0];
  const mac = isMacOs(report?.os);

  const updatePort = (code: number, patch: { label?: string; hidden?: boolean }) => {
    if (!config || !primaryDisplay) return;
    setConfig((prev) => {
      if (!prev) return prev;
      const next = structuredClone(prev);
      const prof = next.displays[primaryDisplay.name] ?? { ports: {} };
      const cur = prof.ports[code] ?? { label: `Input ${code}`, hidden: false };
      prof.ports[code] = { ...cur, ...patch };
      next.displays[primaryDisplay.name] = prof;
      return next;
    });
  };

  const handleTestSwitch = async (code: number) => {
    if (!primaryDisplay) return;
    try {
      const res = await api.switchInput(primaryDisplay.id, code, false);
      showToast(
        `已发送试切指令 → ${res.target_label}`,
        `VCP 0x60 = ${code} (${res.target_hex})`,
        "success"
      );
    } catch (err) {
      const diag = parseDiagnosticError(err);
      showToast("试切失败", diag.hint || diag.message, "error");
    }
  };

  const handleCopyPeer = async () => {
    try {
      await navigator.clipboard.writeText(peerToml);
      showToast("已复制对端配置", "在另一台电脑的设置 → 配置同步中粘贴导入即可", "success");
    } catch {
      showToast("复制失败", "请手动选中下方文本框复制", "warning");
    }
  };

  const handleFinish = async () => {
    if (!config) return;
    const finalized: AppConfig = {
      ...config,
      general: {
        ...config.general,
        onboarding_completed: true,
      },
    };
    try {
      await api.saveConfig(finalized);
      showToast("配置已生效", "全局快捷键已注册，点击托盘即可随时切换", "success");
      if (onFinish) {
        onFinish();
      } else {
        await api.openMainWindow("settings");
      }
    } catch (err) {
      const diag = parseDiagnosticError(err);
      showToast("保存失败", diag.message, "error");
    }
  };

  const keycaps = config ? shortcutToKeycaps(config.hotkey.switch_target, report?.os) : [];

  return (
    <div className="min-h-full bg-[var(--background)] p-4 sm:p-6 flex flex-col items-center justify-center">
      <div className="w-full max-w-2xl bg-[var(--card)] border border-[var(--border)] rounded-2xl shadow-lg overflow-hidden">
        {/* Header */}
        <div className="px-5 py-3.5 bg-[var(--sidebar)] border-b border-[var(--border)] flex items-center justify-between">
          <div className="flex items-center gap-2">
            <span className="text-xs font-semibold">PortShift 首次配置向导</span>
          </div>
          <span className="text-xs text-[var(--muted-foreground)] font-mono">
            步骤 {step} / 3
          </span>
        </div>

        {/* Stepper */}
        <div className="px-6 pt-4 pb-3 border-b border-[var(--card-border)] grid grid-cols-3 gap-2 text-xs">
          {[
            { n: 1 as const, title: "1. 权限与连通性", sub: "自检 DDC/CI 链路" },
            { n: 2 as const, title: "2. 自动探测接口", sub: "读取 0x60 固件码" },
            { n: 3 as const, title: "3. 绑定双端热键", sub: "一键导出同步配置" },
          ].map((item) => {
            const active = step === item.n;
            return (
              <button
                key={item.n}
                onClick={() => setStep(item.n)}
                className={`text-left p-2.5 rounded-lg border transition cursor-pointer ${
                  active
                    ? "border-[var(--primary)] bg-[var(--accent)]"
                    : "border-[var(--border)] bg-[var(--content)] hover:border-[var(--primary)]"
                }`}
              >
                <div className="font-semibold">{item.title}</div>
                <div className="text-[var(--muted-foreground)] mt-0.5">{item.sub}</div>
              </button>
            );
          })}
        </div>

        {/* Step 1: Hardware & Permissions */}
        {step === 1 && (
          <div className="p-6 space-y-4">
            <div className="flex items-start justify-between gap-3">
              <div>
                <h2 className="text-base font-semibold">检查本机权限与显示器 DDC/CI 通信</h2>
                <p className="text-xs text-[var(--muted-foreground)] mt-1">
                  无需手动查 VCP 编码，PortShift 会自动验证与外接显示器的通信链路。
                </p>
              </div>
              <button
                onClick={loadAll}
                className="inline-flex items-center gap-1.5 text-xs px-2.5 py-1.5 rounded-lg bg-[var(--secondary)] border border-[var(--border)] hover:border-[var(--primary)] cursor-pointer shrink-0"
              >
                <RefreshCw className={`w-3.5 h-3.5 ${probing ? "animate-spin" : ""}`} />
                重新检测
              </button>
            </div>

            <div className="space-y-2.5 text-xs">
              {/* External display check */}
              <div className="flex items-center justify-between p-3 rounded-xl bg-[var(--content)] border border-[var(--border)]">
                <div className="flex items-center gap-2.5">
                  <span
                    className={`w-5 h-5 rounded-full text-[var(--primary-foreground)] flex items-center justify-center shrink-0 ${
                      primaryDisplay ? "bg-[var(--success)]" : "bg-[var(--error)]"
                    }`}
                  >
                    {primaryDisplay ? (
                      <Check className="w-3.5 h-3.5" />
                    ) : (
                      <AlertCircle className="w-3.5 h-3.5" />
                    )}
                  </span>
                  <div>
                    <div className="font-semibold">
                      {primaryDisplay
                        ? `已检测到外接显示器：${primaryDisplay.name}`
                        : "尚未检测到外接显示器"}
                    </div>
                    <div className="text-[var(--muted-foreground)]">
                      {primaryDisplay
                        ? `ID: ${primaryDisplay.id} · ${primaryDisplay.backend}`
                        : "请确认外接屏已通电并直连主机"}
                    </div>
                  </div>
                </div>
                <span
                  className={`font-medium ${
                    primaryDisplay ? "text-[var(--success)]" : "text-[var(--error)]"
                  }`}
                >
                  {primaryDisplay ? "已连接" : "未找到"}
                </span>
              </div>

              {/* DDC/CI check */}
              <div className="flex items-center justify-between p-3 rounded-xl bg-[var(--content)] border border-[var(--border)]">
                <div className="flex items-center gap-2.5">
                  <span
                    className={`w-5 h-5 rounded-full text-[var(--primary-foreground)] flex items-center justify-center shrink-0 ${
                      primaryDisplay?.ddc_ok ? "bg-[var(--success)]" : "bg-[var(--warning)]"
                    }`}
                  >
                    {primaryDisplay?.ddc_ok ? (
                      <Check className="w-3.5 h-3.5" />
                    ) : (
                      <AlertCircle className="w-3.5 h-3.5" />
                    )}
                  </span>
                  <div>
                    <div className="font-semibold">
                      {primaryDisplay?.ddc_ok
                        ? "DDC/CI 双向读写测试通过"
                        : "DDC/CI 通信未就绪"}
                    </div>
                    <div className="text-[var(--muted-foreground)]">
                      {primaryDisplay?.ddc_ok
                        ? `响应耗时 ${primaryDisplay.probe_latency_ms}ms · MCCS ${
                            primaryDisplay.mccs_version ?? "标准"
                          }`
                        : "请在显示器 OSD 物理菜单中开启 DDC/CI 开关"}
                    </div>
                  </div>
                </div>
                <span
                  className={`font-medium ${
                    primaryDisplay?.ddc_ok ? "text-[var(--success)]" : "text-[var(--warning)]"
                  }`}
                >
                  {primaryDisplay?.ddc_ok ? "正常" : "待检查"}
                </span>
              </div>

              {/* macOS Accessibility Permission */}
              {mac && (
                <div className="flex items-center justify-between p-3 rounded-xl bg-[var(--content)] border border-[var(--border)]">
                  <div className="flex items-center gap-2.5">
                    <span
                      className={`w-5 h-5 rounded-full text-[var(--primary-foreground)] flex items-center justify-center shrink-0 ${
                        report?.accessibility_granted
                          ? "bg-[var(--success)]"
                          : "bg-[var(--warning)]"
                      }`}
                    >
                      {report?.accessibility_granted ? (
                        <Check className="w-3.5 h-3.5" />
                      ) : (
                        <AlertCircle className="w-3.5 h-3.5" />
                      )}
                    </span>
                    <div>
                      <div className="font-semibold">macOS 辅助功能权限（用于全局快捷键）</div>
                      <div className="text-[var(--muted-foreground)]">
                        授予后可在任意全屏应用中盲切屏幕
                      </div>
                    </div>
                  </div>
                  {report?.accessibility_granted ? (
                    <span className="text-[var(--success)] font-medium">已授予</span>
                  ) : (
                    <button
                      onClick={() => api.openAccessibilitySettings()}
                      className="px-2.5 py-1 rounded-lg bg-[var(--primary)] text-[var(--primary-foreground)] font-medium cursor-pointer"
                    >
                      去授权
                    </button>
                  )}
                </div>
              )}
            </div>
          </div>
        )}

        {/* Step 2: Port Mapping */}
        {step === 2 && primaryDisplay && config && (
          <div className="p-6 space-y-4">
            <div>
              <h2 className="text-base font-semibold">
                已自动解析 {primaryDisplay.name} 的 {primaryDisplay.inputs.length} 个输入源
              </h2>
              <p className="text-xs text-[var(--muted-foreground)] mt-1">
                {primaryDisplay.input_cap_excerpt ? (
                  <>
                    固件原始返回：
                    <code className="font-mono px-1.5 py-0.5 rounded bg-[var(--secondary)] text-[var(--code-foreground)]">
                      {primaryDisplay.input_cap_excerpt}
                    </code>
                    ，当前激活端口已自动标为本机。
                  </>
                ) : (
                  "为每个常用接口起名并选择默认盲切的对端目标，勾选右侧复选框控制托盘显示。"
                )}
              </p>
            </div>

            <div className="space-y-2 text-xs">
              {primaryDisplay.inputs.map((port) => {
                const custom = config.displays[primaryDisplay.name]?.ports[port.code];
                const labelVal = custom?.label ?? port.label;
                const hiddenVal = custom?.hidden ?? port.hidden;
                const isTarget = config.hotkey.target_input === port.code;

                return (
                  <div
                    key={port.code}
                    className={`grid grid-cols-12 gap-2 items-center p-2.5 rounded-xl bg-[var(--content)] border ${
                      port.is_current
                        ? "border-[var(--primary)]"
                        : "border-[var(--border)]"
                    } ${hiddenVal && !port.is_current ? "opacity-70" : ""}`}
                  >
                    <div className="col-span-2 font-mono font-semibold">
                      {port.code} ({port.hex})
                    </div>
                    <div className="col-span-5">
                      <input
                        type="text"
                        value={labelVal}
                        onChange={(e) => updatePort(port.code, { label: e.target.value })}
                        className="w-full px-2 py-1 rounded-md bg-[var(--card)] border border-[var(--border)] text-xs text-[var(--foreground)]"
                      />
                    </div>
                    <div className="col-span-4 flex items-center gap-1.5">
                      {port.is_current ? (
                        <span className="px-2 py-0.5 rounded-full bg-[var(--primary)] text-[var(--primary-foreground)]">
                          ✓ 本机当前
                        </span>
                      ) : (
                        <>
                          <button
                            onClick={() =>
                              setConfig((prev) =>
                                prev
                                  ? {
                                      ...prev,
                                      hotkey: { ...prev.hotkey, target_input: port.code },
                                    }
                                  : prev
                              )
                            }
                            className={`px-2 py-0.5 rounded-md border cursor-pointer ${
                              isTarget
                                ? "bg-[var(--primary)] text-[var(--primary-foreground)] border-[var(--primary)]"
                                : "bg-[var(--secondary)] border-[var(--border)]"
                            }`}
                          >
                            {isTarget ? "★ 盲切目标" : "设为目标"}
                          </button>
                          <button
                            onClick={() => handleTestSwitch(port.code)}
                            className="px-2 py-0.5 rounded-md bg-[var(--card)] border border-[var(--border)] hover:border-[var(--primary)] cursor-pointer"
                          >
                            试切
                          </button>
                        </>
                      )}
                    </div>
                    <div className="col-span-1 text-right">
                      <input
                        type="checkbox"
                        checked={!hiddenVal}
                        onChange={(e) => updatePort(port.code, { hidden: !e.target.checked })}
                        className="accent-[var(--primary)] cursor-pointer"
                        title="在托盘中显示"
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* Step 3: Symmetric Hotkey & Peer Export */}
        {step === 3 && config && (
          <div className="p-6 space-y-4">
            <div>
              <h2 className="text-base font-semibold">设定“双端对称”一键盲切快捷键</h2>
              <p className="text-xs text-[var(--muted-foreground)] mt-1">
                在 Mac 按下切往 Windows，在 Windows 按同一组键切回 Mac。
              </p>
            </div>

            <div className="p-4 rounded-xl bg-[var(--content)] border border-[var(--border)] flex flex-wrap items-center justify-between gap-3 text-xs">
              <div>
                <div className="font-semibold">主切换快捷键（切往对端主机）</div>
                <div className="text-[var(--muted-foreground)] mt-0.5">
                  本机触发 → 切换至{" "}
                  <strong className="text-[var(--foreground)]">
                    {config.hotkey.target_input !== null
                      ? `VCP 0x60 = ${config.hotkey.target_input}`
                      : "未指定目标接口"}
                  </strong>
                </div>
              </div>
              <button
                onClick={() => setRecordingHotkey((v) => !v)}
                className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg border transition cursor-pointer ${
                  recordingHotkey
                    ? "border-[var(--primary)] bg-[var(--accent)] text-[var(--primary)]"
                    : "border-[var(--border)] bg-[var(--card)] hover:border-[var(--primary)]"
                }`}
              >
                {recordingHotkey ? (
                  <>
                    <Keyboard className="w-3.5 h-3.5" />
                    <span>请按下组合键… (Esc 取消)</span>
                  </>
                ) : keycaps.length > 0 ? (
                  keycaps.map((cap, idx) => (
                    <span key={cap} className="inline-flex items-center gap-1">
                      {idx > 0 && <span>+</span>}
                      <span className="keycap">{cap}</span>
                    </span>
                  ))
                ) : (
                  <span>点击录制快捷键</span>
                )}
              </button>
            </div>

            <div className="p-4 rounded-xl bg-[var(--content)] border border-[var(--border)] space-y-2 text-xs">
              <div className="flex items-center justify-between">
                <span className="font-semibold">
                  自动生成的对端（{mac ? "Windows" : "macOS"}）对称配置
                </span>
                <button
                  onClick={handleCopyPeer}
                  className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-[var(--secondary)] border border-[var(--border)] hover:border-[var(--primary)] cursor-pointer"
                >
                  <Copy className="w-3.5 h-3.5" />
                  复制 config.toml
                </button>
              </div>
              <pre className="p-2.5 rounded-lg bg-[var(--card)] border border-[var(--border)] font-mono text-[11px] text-[var(--code-foreground)] overflow-x-auto max-h-44 leading-relaxed select-text">
                {peerToml || "# 正在生成对端对称配置…"}
              </pre>
            </div>
          </div>
        )}

        {/* Footer */}
        <div className="px-6 py-3.5 bg-[var(--sidebar)] border-t border-[var(--border)] flex items-center justify-between text-xs">
          <button
            disabled={step === 1}
            onClick={() => setStep((s) => (s > 1 ? ((s - 1) as 1 | 2 | 3) : s))}
            className={`px-3 py-1.5 rounded-lg border border-[var(--border)] bg-[var(--card)] text-[var(--foreground)] cursor-pointer ${
              step === 1 ? "opacity-40 cursor-not-allowed" : ""
            }`}
          >
            上一步
          </button>

          {step < 3 ? (
            <button
              onClick={() => setStep((s) => (s < 3 ? ((s + 1) as 1 | 2 | 3) : s))}
              className="px-4 py-1.5 rounded-lg bg-[var(--primary)] text-[var(--primary-foreground)] font-medium cursor-pointer"
            >
              下一步
            </button>
          ) : (
            <button
              onClick={handleFinish}
              className="px-4 py-1.5 rounded-lg bg-[var(--primary)] text-[var(--primary-foreground)] font-medium cursor-pointer"
            >
              完成并启用快捷键
            </button>
          )}
        </div>
      </div>

      {toast && (
        <div className="fixed bottom-5 left-1/2 -translate-x-1/2 z-50">
          <HudBanner payload={toast} />
        </div>
      )}
    </div>
  );
}

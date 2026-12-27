import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppConfig,
  HudPayload,
  ProbeReport,
  SwitchResult,
} from "../types/portshift";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

// Graceful web preview mock data when running `npm run dev` outside Tauri
let webMockConfig: AppConfig = {
  general: {
    autostart: false,
    show_hud: true,
    show_unused_ports: false,
    onboarding_completed: true,
    local_host_label: "Mac",
  },
  hotkey: {
    switch_target: "Control+Alt+S",
    target_input: 16,
    local_input: 15,
    direct_hotkeys: {
      15: "Control+Alt+1",
      16: "Control+Alt+2",
    },
  },
  display: {
    model: "P275MV PLUS",
    read_wait_ms: 120,
    retry_count: 3,
    retry_interval_ms: 80,
  },
  wol: {
    enabled: true,
    target_input: 16,
    mac_address: "A0:AD:9F:C7:0B:17",
    broadcast_addr: "255.255.255.255:9",
    delay_ms: 2000,
  },
  displays: {
    "P275MV PLUS": {
      ports: {
        15: { label: "Mac (Type-C 一线通)", hidden: false },
        16: { label: "Windows PC (DP)", hidden: false },
        17: { label: "HDMI 1", hidden: true },
        18: { label: "HDMI 2", hidden: true },
      },
    },
  },
};

let webCurrentInput = 15;
let webBrightness = 45;

function buildWebMockProbe(): ProbeReport {
  const prof = webMockConfig.displays["P275MV PLUS"]?.ports ?? {};
  return {
    os: "macos",
    arch: "aarch64",
    accessibility_granted: true,
    ddc_latency_ms: 94,
    displays: [
      {
        id: "3EB55E52-P275MV-PLUS",
        index: 1,
        name: "P275MV PLUS",
        manufacturer: "KTC",
        serial: "0000000000000",
        backend: "IOAVService (Preview)",
        mccs_version: "2.1",
        raw_capabilities:
          "(prot(monitor)type(lcd)model(P275MV PLUS)vcp(10 60(11 12 0F 10))mccs_ver(2.1))",
        input_cap_excerpt: "60(11 12 0F 10)",
        current_input: webCurrentInput,
        brightness: { current: webBrightness, max: 100 },
        probe_latency_ms: 94,
        ddc_ok: true,
        inputs: [
          {
            code: 15,
            hex: "0x0F",
            label: prof[15]?.label || "Mac (Type-C 一线通)",
            badge: "C",
            is_current: webCurrentInput === 15,
            hidden: prof[15]?.hidden ?? false,
            hotkey: webMockConfig.hotkey.direct_hotkeys[15] ?? null,
            is_default_target: webMockConfig.hotkey.target_input === 15,
            wol_enabled: webMockConfig.wol.enabled && webMockConfig.wol.target_input === 15,
          },
          {
            code: 16,
            hex: "0x10",
            label: prof[16]?.label || "Windows PC (DP)",
            badge: "DP",
            is_current: webCurrentInput === 16,
            hidden: prof[16]?.hidden ?? false,
            hotkey: webMockConfig.hotkey.direct_hotkeys[16] ?? null,
            is_default_target: webMockConfig.hotkey.target_input === 16,
            wol_enabled: webMockConfig.wol.enabled && webMockConfig.wol.target_input === 16,
          },
          {
            code: 17,
            hex: "0x11",
            label: prof[17]?.label || "HDMI 1",
            badge: "H1",
            is_current: webCurrentInput === 17,
            hidden: prof[17]?.hidden ?? true,
            hotkey: webMockConfig.hotkey.direct_hotkeys[17] ?? null,
            is_default_target: webMockConfig.hotkey.target_input === 17,
            wol_enabled: false,
          },
          {
            code: 18,
            hex: "0x12",
            label: prof[18]?.label || "HDMI 2",
            badge: "H2",
            is_current: webCurrentInput === 18,
            hidden: prof[18]?.hidden ?? true,
            hotkey: webMockConfig.hotkey.direct_hotkeys[18] ?? null,
            is_default_target: webMockConfig.hotkey.target_input === 18,
            wol_enabled: false,
          },
        ],
      },
    ],
  };
}

export const api = {
  async probeDisplays(): Promise<ProbeReport> {
    if (!isTauriRuntime()) return buildWebMockProbe();
    return invoke<ProbeReport>("probe_displays");
  },

  async getCachedProbe(): Promise<ProbeReport> {
    if (!isTauriRuntime()) return buildWebMockProbe();
    return invoke<ProbeReport>("get_cached_probe");
  },

  async switchInput(
    displayId: string | null,
    targetCode: number,
    triggerWol = true
  ): Promise<SwitchResult> {
    if (!isTauriRuntime()) {
      webCurrentInput = targetCode;
      return {
        display_id: displayId || "3EB55E52-P275MV-PLUS",
        display_name: "P275MV PLUS",
        target_code: targetCode,
        target_hex: `0x${targetCode.toString(16).toUpperCase().padStart(2, "0")}`,
        target_label:
          webMockConfig.displays["P275MV PLUS"]?.ports[targetCode]?.label ||
          `Input ${targetCode}`,
        attempts: 1,
        wol_sent: triggerWol && webMockConfig.wol.enabled && targetCode === webMockConfig.wol.target_input,
        elapsed_ms: 42,
      };
    }
    return invoke<SwitchResult>("switch_input", {
      displayId,
      targetCode,
      triggerWol,
    });
  },

  async setBrightness(displayId: string | null, value: number): Promise<number> {
    if (!isTauriRuntime()) {
      webBrightness = value;
      return value;
    }
    return invoke<number>("set_brightness", { displayId, value });
  },

  async getConfig(): Promise<AppConfig> {
    if (!isTauriRuntime()) return structuredClone(webMockConfig);
    return invoke<AppConfig>("get_config");
  },

  async saveConfig(newConfig: AppConfig): Promise<AppConfig> {
    if (!isTauriRuntime()) {
      webMockConfig = structuredClone(newConfig);
      return structuredClone(webMockConfig);
    }
    return invoke<AppConfig>("save_config", { newConfig });
  },

  async exportPeerConfig(): Promise<string> {
    if (!isTauriRuntime()) {
      return `[hotkey]\nswitch_target = "${webMockConfig.hotkey.switch_target}"\ntarget_input = ${webMockConfig.hotkey.local_input ?? 15}\nlocal_input = ${webMockConfig.hotkey.target_input ?? 16}\n\n[display]\nmodel = "${webMockConfig.display.model ?? "P275MV PLUS"}"\nread_wait_ms = ${webMockConfig.display.read_wait_ms}\nretry_count = ${webMockConfig.display.retry_count}\n`;
    }
    return invoke<string>("export_peer_config");
  },

  async importConfigToml(tomlStr: string): Promise<AppConfig> {
    if (!isTauriRuntime()) return structuredClone(webMockConfig);
    return invoke<AppConfig>("import_config_toml", { tomlStr });
  },

  async sendTestWol(mac: string, broadcast?: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>("send_test_wol", { mac, broadcast: broadcast || null });
  },

  async getConfigPath(): Promise<string> {
    if (!isTauriRuntime()) return "~/.config/portshift/config.toml";
    return invoke<string>("get_config_path");
  },

  async openMainWindow(view: "settings" | "wizard"): Promise<void> {
    if (!isTauriRuntime()) {
      const url = new URL(window.location.href);
      url.searchParams.set("view", view);
      window.history.pushState({}, "", url.toString());
      window.dispatchEvent(new PopStateEvent("popstate"));
      return;
    }
    return invoke<void>("open_main_window", { view });
  },

  async openAccessibilitySettings(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>("open_accessibility_settings");
  },

  async quitApp(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke<void>("quit_app");
  },

  async onHud(cb: (payload: HudPayload) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<HudPayload>("portshift:hud", (e) => cb(e.payload));
  },

  async onNavigate(cb: (view: string) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<string>("portshift:navigate", (e) => cb(e.payload));
  },

  async onProbeUpdated(cb: (report: ProbeReport) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<ProbeReport>("portshift:probe-updated", (e) => cb(e.payload));
  },

  async onConfigUpdated(cb: (cfg: AppConfig) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<AppConfig>("portshift:config-updated", (e) => cb(e.payload));
  },

  async onPopoverOpened(cb: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen("portshift:popover-opened", () => cb());
  },
};

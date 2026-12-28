export interface VcpValue {
  current: number;
  max: number;
}

export interface InputPort {
  code: number;
  hex: string;
  label: string;
  badge: string;
  is_current: boolean;
  hidden: boolean;
  hotkey: string | null;
  is_default_target: boolean;
  wol_enabled: boolean;
}

export interface DisplayInfo {
  id: string;
  index: number;
  name: string;
  manufacturer: string | null;
  serial: string | null;
  backend: string;
  mccs_version: string | null;
  raw_capabilities: string | null;
  input_cap_excerpt: string | null;
  current_input: number | null;
  inputs: InputPort[];
  brightness: VcpValue | null;
  probe_latency_ms: number;
  ddc_ok: boolean;
}

export interface ProbeReport {
  os: string;
  arch: string;
  accessibility_granted: boolean;
  displays: DisplayInfo[];
  ddc_latency_ms: number;
}

export interface SwitchResult {
  display_id: string;
  display_name: string;
  target_code: number;
  target_hex: string;
  target_label: string;
  attempts: number;
  wol_sent: boolean;
  elapsed_ms: number;
}

export interface PortCustomization {
  label: string;
  hidden: boolean;
  hotkey?: string | null;
}

export interface DisplayProfile {
  ports: Record<string, PortCustomization>;
}

export interface GeneralConfig {
  autostart: boolean;
  show_hud: boolean;
  show_unused_ports: boolean;
  onboarding_completed: boolean;
  local_host_label: string;
}

export interface HotkeyConfig {
  switch_target: string;
  target_input: number | null;
  local_input: number | null;
  direct_hotkeys: Record<number, string>;
}

export interface DisplayDdcConfig {
  model: string | null;
  read_wait_ms: number;
  retry_count: number;
  retry_interval_ms: number;
}

export interface WolConfig {
  enabled: boolean;
  target_input: number | null;
  mac_address: string;
  broadcast_addr: string;
  delay_ms: number;
}

export interface AppConfig {
  general: GeneralConfig;
  hotkey: HotkeyConfig;
  display: DisplayDdcConfig;
  wol: WolConfig;
  displays: Record<string, DisplayProfile>;
}

export interface HudPayload {
  title: string;
  subtitle: string;
  kind: "success" | "info" | "warning" | "error" | string;
}

export interface DiagnosticError {
  message: string;
  hint?: string | null;
}

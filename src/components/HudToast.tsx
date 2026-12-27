import { useEffect, useState } from "react";
import { api } from "../lib/api";
import type { HudPayload } from "../types/portshift";

interface HudBannerProps {
  payload: HudPayload | null;
}

export function HudBanner({ payload }: HudBannerProps) {
  if (!payload) return null;

  const dotColor =
    payload.kind === "error"
      ? "bg-[var(--error)]"
      : payload.kind === "warning"
        ? "bg-[var(--warning)]"
        : payload.kind === "info"
          ? "bg-[var(--primary)]"
          : "bg-[var(--success)]";

  const borderColor =
    payload.kind === "error" ? "border-[var(--error)]" : "border-[var(--primary)]";

  return (
    <div
      className={`animate-hud flex items-center gap-3 px-4 py-2.5 rounded-2xl bg-[var(--card)] border ${borderColor} shadow-lg max-w-[360px]`}
    >
      <span className={`w-2.5 h-2.5 rounded-full shrink-0 ${dotColor}`} />
      <div className="text-xs min-w-0">
        <div className="font-semibold text-[var(--foreground)] truncate">
          {payload.title}
        </div>
        {payload.subtitle && (
          <div className="text-[var(--muted-foreground)] font-mono truncate">
            {payload.subtitle}
          </div>
        )}
      </div>
    </div>
  );
}

/** Standalone transparent HUD window (`?view=hud`) driven by backend Tauri events. */
export function StandaloneHudView() {
  const [payload, setPayload] = useState<HudPayload | null>(null);

  useEffect(() => {
    document.body.classList.add("transparent-window");
    document.body.classList.remove("solid-window");

    let unlisten: (() => void) | undefined;
    api.onHud((next) => setPayload(next)).then((fn) => {
      unlisten = fn;
    });

    return () => {
      unlisten?.();
    };
  }, []);

  return (
    <div className="w-full h-full flex items-center justify-center p-2 pointer-events-none">
      <HudBanner payload={payload} />
    </div>
  );
}

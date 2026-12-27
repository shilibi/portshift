export function isMacOs(os?: string): boolean {
  if (os) {
    return os.toLowerCase() === "macos";
  }
  return typeof navigator !== "undefined" && /Mac|iPod|iPhone|iPad/i.test(navigator.platform);
}

/**
 * Formats an internal shortcut string like `"Control+Alt+S"` for the current OS:
 * - macOS: `"⌃⌥S"`
 * - Windows: `"Ctrl+Alt+S"`
 */
export function formatShortcutForOs(shortcut: string, os?: string): string {
  if (!shortcut.trim()) return "未设置";
  const parts = shortcut
    .split("+")
    .map((p) => p.trim())
    .filter(Boolean);

  if (isMacOs(os)) {
    return parts
      .map((part) => {
        switch (part.toLowerCase()) {
          case "control":
          case "ctrl":
            return "⌃";
          case "alt":
          case "option":
            return "⌥";
          case "shift":
            return "⇧";
          case "super":
          case "cmd":
          case "command":
          case "meta":
            return "⌘";
          default:
            return part.toUpperCase();
        }
      })
      .join("");
  }

  return parts
    .map((part) => {
      switch (part.toLowerCase()) {
        case "control":
        case "ctrl":
          return "Ctrl";
        case "alt":
        case "option":
          return "Alt";
        case "shift":
          return "Shift";
        case "super":
        case "cmd":
        case "command":
        case "meta":
          return "Win";
        default:
          return part.toUpperCase();
      }
    })
    .join("+");
}

/**
 * Formats a shortcut into individual keycap tokens for visual display.
 */
export function shortcutToKeycaps(shortcut: string, os?: string): string[] {
  if (!shortcut.trim()) return [];
  const mac = isMacOs(os);
  return shortcut
    .split("+")
    .map((p) => p.trim())
    .filter(Boolean)
    .map((part) => {
      switch (part.toLowerCase()) {
        case "control":
        case "ctrl":
          return mac ? "⌃ Control" : "Ctrl";
        case "alt":
        case "option":
          return mac ? "⌥ Option" : "Alt";
        case "shift":
          return mac ? "⇧ Shift" : "Shift";
        case "super":
        case "cmd":
        case "command":
        case "meta":
          return mac ? "⌘ Cmd" : "Win";
        default:
          return part.toUpperCase();
      }
    });
}

/**
 * Converts a browser KeyboardEvent into a canonical Tauri shortcut string (e.g. "Control+Alt+S").
 */
export function keyboardEventToShortcut(e: KeyboardEvent): string | null {
  const ignoredKeys = new Set(["Control", "Alt", "Shift", "Meta", "Dead", "Process"]);
  if (ignoredKeys.has(e.key)) {
    return null;
  }

  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Control");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");

  if (mods.length === 0) {
    return null;
  }

  let key = e.code;
  if (key.startsWith("Key")) {
    key = key.slice(3);
  } else if (key.startsWith("Digit")) {
    key = key.slice(5);
  } else if (e.key.length === 1) {
    key = e.key.toUpperCase();
  }

  return [...mods, key].join("+");
}

export function parseDiagnosticError(err: unknown): { message: string; hint?: string } {
  const raw = typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
  try {
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed.message === "string") {
      return { message: parsed.message, hint: parsed.hint ?? undefined };
    }
  } catch {
    // Plain error string
  }
  return { message: raw };
}

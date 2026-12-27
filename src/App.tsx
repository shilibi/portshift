import { useEffect, useState } from "react";
import { api } from "./lib/api";
import { PopoverView } from "./components/PopoverView";
import { SettingsView } from "./components/SettingsView";
import { WizardView } from "./components/WizardView";
import { StandaloneHudView } from "./components/HudToast";

type ViewMode = "popover" | "settings" | "wizard" | "hud";

function readViewFromLocation(): ViewMode {
  const params = new URLSearchParams(window.location.search);
  const v = params.get("view");
  if (v === "popover" || v === "wizard" || v === "hud" || v === "settings") {
    return v;
  }
  return "settings";
}

export default function App() {
  const [view, setView] = useState<ViewMode>(readViewFromLocation);

  useEffect(() => {
    const onPopState = () => setView(readViewFromLocation());
    window.addEventListener("popstate", onPopState);

    let unlisten: (() => void) | undefined;
    if (view !== "popover" && view !== "hud") {
      api.onNavigate((target) => {
        if (target === "wizard" || target === "settings") {
          setView(target);
        }
      }).then((fn) => {
        unlisten = fn;
      });
    }

    return () => {
      window.removeEventListener("popstate", onPopState);
      unlisten?.();
    };
  }, [view]);

  if (view === "hud") {
    return <StandaloneHudView />;
  }

  if (view === "popover") {
    return <PopoverView />;
  }

  if (view === "wizard") {
    return <WizardView onFinish={() => setView("settings")} />;
  }

  return <SettingsView onOpenWizard={() => setView("wizard")} />;
}

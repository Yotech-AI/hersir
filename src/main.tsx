import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { onboardingPending } from "./api";
import { applyAppearance, getAppearance } from "./lib/appearance";
import { startGlass } from "./lib/glass";
import "./styles/fonts.css";
import "./styles/tokens.css";
import "./styles/components.css";
import "./styles/app.css";
import "./styles/changes.css";
import "./styles/screenshots.css";
import "./styles/terminal.css";
import "./styles/docs.css";
import "./styles/teams.css";
import "./styles/appearance.css";

// The font, text sizes, theme and density (Settings → Appearance), before anything is drawn.
applyAppearance(document.documentElement, getAppearance());
// The glass behind the islands (GA-292), then it follows the switch, the theme and the system.
startGlass();

// GA-164: a new install opens on the first start's onboarding. Gizai asks whether it waits before drawing anything, so the
// chat doesn't show for a moment first; when that can't be asked, the app opens as it always did.
onboardingPending().catch(() => false).then((onboarding) => {
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <App onboarding={onboarding} />
    </React.StrictMode>,
  );
});

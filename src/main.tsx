import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { PageErrorBoundary } from "./components/PageError/PageErrorBoundary";
import { MotionRoot } from "./app/MotionRoot/MotionRoot";
import { motionStore } from "./lib/motionPolicy";
import { ThemeProvider } from "./theme/ThemeProvider";
import { enableTestnetWording } from "./i18n";
import { appInfo, isTestnetBuild } from "./lib/ipc/app/about";
import "./styles/tokens.css";
import "./styles/global.css";
import "./styles/motion.css";

// data-motion on <html> before the first paint, so no CSS moment starts
// before the setting is known.
motionStore.syncDocument();

// The TESTNET bundle trades test funds: its text never says "real money".
void appInfo()
  .then((info) => {
    if (isTestnetBuild(info)) enableTestnetWording();
  })
  .catch(() => undefined);

const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement);

function render(content: React.ReactNode) {
  root.render(
    <React.StrictMode>
      {/* The motion level (Settings, Motion, and the OS reduce setting) for
          CSS (data-motion) and framer-motion alike. */}
      <MotionRoot>
        <ThemeProvider>
          <PageErrorBoundary onRetry={() => window.location.reload()}>{content}</PageErrorBoundary>
        </ThemeProvider>
      </MotionRoot>
    </React.StrictMode>,
  );
}

// Dev-only screenshot harness (`?shot=<page>`, see dev/shot/ShotHarness.tsx).
// `import.meta.env.DEV` is replaced with `false` at build time, so this branch
// and the dynamic import behind it are dropped from the production bundle.
const shot = import.meta.env.DEV ? new URLSearchParams(window.location.search).get("shot") : null;

if (import.meta.env.DEV && shot) {
  // `&theme=dark` (or light, contrast) for a screenshot in that theme, before the provider reads it.
  const theme = new URLSearchParams(window.location.search).get("theme");
  if (theme) localStorage.setItem("aleph-edge-theme", theme);
  void import("./dev/shot/ShotHarness").then(({ ShotHarness, isShotName }) =>
    render(isShotName(shot) ? <ShotHarness shot={shot} /> : <App />),
  );
} else {
  render(<App />);
}

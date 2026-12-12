import { MotionConfig } from "motion/react";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { askAhead } from "./api";
import { rememberChannel } from "./channel";
import { ToastProvider } from "./components/Toast";
import "./tokens.css";
import "./base.css";

// The first requests leave now, with the page still being drawn (api.ts).
askAhead();
// The tag of the link this visit arrived by, kept for the sign-up (channel.ts).
rememberChannel();

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <MotionConfig reducedMotion="user">
      <ToastProvider>
        <App />
      </ToastProvider>
    </MotionConfig>
  </StrictMode>,
);

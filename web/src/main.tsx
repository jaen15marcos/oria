import { MotionConfig } from "motion/react";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { ToastProvider } from "./components/Toast";
import { Gallery } from "./Gallery";
import "./tokens.css";
import "./base.css";

// The gallery is the whole app until the first screens arrive in M1.
createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <MotionConfig reducedMotion="user">
      <ToastProvider>
        <Gallery />
      </ToastProvider>
    </MotionConfig>
  </StrictMode>,
);

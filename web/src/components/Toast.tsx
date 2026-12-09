import {
  createContext,
  use,
  useCallback,
  useEffect,
  useState,
  type ReactNode,
} from "react";
import { Button } from "./Button";
import "./Toast.css";

export type ToastContent = {
  message: string;
  /** At most one action. */
  action?: { label: string; onClick: () => void };
};

const VISIBLE_MS = 4000;

const ToastContext = createContext<((toast: ToastContent) => void) | null>(
  null,
);

/** Returns the function that shows a toast. A new toast replaces the one on screen. */
export function useToast(): (toast: ToastContent) => void {
  const show = use(ToastContext);
  if (!show) throw new Error("useToast needs a ToastProvider above it");
  return show;
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<(ToastContent & { id: number }) | null>(
    null,
  );
  // Two separate holds: the pointer leaving must not release a toast that still has the focus.
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const held = hovered || focused;
  const show = useCallback((content: ToastContent) => {
    setHovered(false);
    setFocused(false);
    setToast((before) => ({ ...content, id: (before?.id ?? 0) + 1 }));
  }, []);

  // Leaves on its own, but never while the pointer or the focus is on it.
  useEffect(() => {
    if (!toast || held) return;
    const timer = setTimeout(() => setToast(null), VISIBLE_MS);
    return () => clearTimeout(timer);
  }, [toast, held]);

  return (
    <ToastContext value={show}>
      {children}
      {/* The live region is always present, so assistive technology hears what arrives in it. */}
      <div className="toast-region" role="status" aria-live="polite">
        {toast && (
          <div
            key={toast.id}
            className="toast"
            role="presentation"
            onMouseEnter={() => setHovered(true)}
            onMouseLeave={() => setHovered(false)}
            onFocus={() => setFocused(true)}
            onBlur={() => setFocused(false)}
          >
            <span className="toast-message">{toast.message}</span>
            {toast.action && (
              <Button
                variant="plain"
                onClick={() => {
                  // Dismiss first: the action may show a toast of its own.
                  setToast(null);
                  toast.action?.onClick();
                }}
              >
                {toast.action.label}
              </Button>
            )}
          </div>
        )}
      </div>
    </ToastContext>
  );
}

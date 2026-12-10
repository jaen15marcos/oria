import { X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { Dialog } from "radix-ui";
import { useRef, type ReactNode } from "react";
import { spring } from "../motion";
import "./Sheet.css";

export type SheetProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  children: ReactNode;
};

const rootToken = (name: string) =>
  getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/**
 * Where an overlay comes from and leaves to. On a phone it rises from the bottom edge. From
 * tablet width a sheet stands in the middle of the screen (Sheet.css), so it fades in place.
 */
function away(kind: "sheet" | "cover") {
  if (kind === "sheet" && rootToken("--sheet-form") === "1") {
    return { opacity: 0, scale: Number(rootToken("--scale-enter")) || 1, y: 0 };
  }
  return { opacity: 1, scale: 1, y: "100%" };
}

/*
 * Radix Dialog gives the focus trap, Escape, the return of focus to the opener and the
 * dialog semantics. Not for routine choices (spec 10.4).
 */
function Overlay({
  kind,
  open,
  onOpenChange,
  title,
  children,
}: SheetProps & { kind: "sheet" | "cover" }) {
  // Focus goes back to whatever had it when the overlay opened (Radix only knows its own Trigger).
  const opener = useRef<Element | null>(null);
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <AnimatePresence>
        {open && (
          <Dialog.Portal forceMount>
            {/* Radix locks the page's scroll inside Dialog.Overlay, so each kind renders one. */}
            {kind === "sheet" ? (
              <Dialog.Overlay asChild>
                <motion.div
                  className="sheet-scrim"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={spring}
                />
              </Dialog.Overlay>
            ) : (
              <Dialog.Overlay className="sheet-backdrop" />
            )}
            <Dialog.Content
              asChild
              aria-describedby={undefined}
              onOpenAutoFocus={() => {
                opener.current = document.activeElement;
              }}
              onCloseAutoFocus={(event) => {
                event.preventDefault();
                if (opener.current instanceof HTMLElement)
                  opener.current.focus();
              }}
            >
              <motion.div
                className={`sheet sheet-${kind}`}
                initial={away(kind)}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={away(kind)}
                transition={spring}
              >
                {kind === "sheet" && (
                  <span className="sheet-grabber" aria-hidden="true" />
                )}
                <header className="sheet-header">
                  <Dialog.Title className="sheet-title">{title}</Dialog.Title>
                  <Dialog.Close className="sheet-close" aria-label="Close">
                    <X aria-hidden="true" />
                  </Dialog.Close>
                </header>
                <div className="sheet-body">{children}</div>
              </motion.div>
            </Dialog.Content>
          </Dialog.Portal>
        )}
      </AnimatePresence>
    </Dialog.Root>
  );
}

/** Slides up over a dimmed page. Closes on Escape, the close button and the dimmed area. */
export function Sheet(props: SheetProps) {
  return <Overlay kind="sheet" {...props} />;
}

/** Covers the whole screen, for a flow with its own steps. Closes on Escape and the close button. */
export function FullScreenCover(props: SheetProps) {
  return <Overlay kind="cover" {...props} />;
}

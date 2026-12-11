import { useEffect, useRef, useState, type ReactNode } from "react";
import "./Reveal.css";

/**
 * Shows what is inside once, as it first comes into view: a short rise and fade (the styles
 * drop the movement for people who ask for less). `order` staggers neighbours: the second of
 * a pair follows the first.
 */
export function Reveal({
  order = 0,
  children,
}: {
  order?: number;
  children: ReactNode;
}) {
  const element = useRef<HTMLDivElement>(null);
  const [shown, setShown] = useState(false);

  useEffect(() => {
    const target = element.current;
    if (!target) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setShown(true);
          observer.disconnect();
        }
      },
      // A little inside the bottom edge, so the rise happens in view.
      { rootMargin: "0% 0% -10% 0%" },
    );
    observer.observe(target);
    return () => observer.disconnect();
  }, []);

  return (
    <div
      ref={element}
      className="reveal"
      data-shown={shown}
      style={{ "--order": order }}
    >
      {children}
    </div>
  );
}

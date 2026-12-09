import { motion } from "motion/react";
import { useSpring } from "../motion";
import "./ProgressRing.css";

export type ProgressRingProps = { value: number; label: string };

// Geometry in the units of the 100 by 100 view box; the stroke width is a token.
const RADIUS = 45;

export function ProgressRing({ value, label }: ProgressRingProps) {
  // Not a number (0 of 0 done) shows as nothing done, never as "NaN%".
  const shown = Number.isNaN(value)
    ? 0
    : Math.round(Math.min(100, Math.max(0, value)));
  const transition = useSpring();
  return (
    <div
      className="ring"
      role="progressbar"
      aria-label={label}
      aria-valuenow={shown}
      aria-valuemin={0}
      aria-valuemax={100}
    >
      <svg viewBox="0 0 100 100" aria-hidden="true">
        <circle className="ring-track" cx="50" cy="50" r={RADIUS} />
        <motion.circle
          className="ring-value"
          cx="50"
          cy="50"
          r={RADIUS}
          initial={{ pathLength: 0 }}
          animate={{ pathLength: shown / 100 }}
          transition={transition}
        />
      </svg>
      <span className="ring-text">{shown}%</span>
    </div>
  );
}

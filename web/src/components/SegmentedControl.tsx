import { motion } from "motion/react";
import { useId, useRef, type KeyboardEvent } from "react";
import { spring } from "../motion";
import "./SegmentedControl.css";

export type Segment<T extends string> = { value: T; label: string };

export type SegmentedControlProps<T extends string> = {
  /** The accessible name of the group; it has no visible label of its own. */
  label: string;
  options: Segment<T>[];
  value: T;
  onChange: (value: T) => void;
};

const steps: Record<string, number> = {
  ArrowRight: 1,
  ArrowDown: 1,
  ArrowLeft: -1,
  ArrowUp: -1,
};

export function SegmentedControl<T extends string>({
  label,
  options,
  value,
  onChange,
}: SegmentedControlProps<T>) {
  if (options.length < 2 || options.length > 4) {
    throw new Error(
      `SegmentedControl takes 2 to 4 options, got ${options.length}`,
    );
  }
  const thumb = useId();
  const group = useRef<HTMLDivElement>(null);

  function onKeyDown(event: KeyboardEvent, index: number) {
    const step = steps[event.key];
    if (step === undefined) return;
    event.preventDefault();
    const next = (index + step + options.length) % options.length;
    onChange((options[next] as Segment<T>).value);
    group.current
      ?.querySelectorAll<HTMLElement>('[role="radio"]')
      [next]?.focus();
  }

  return (
    <div ref={group} className="segmented" role="radiogroup" aria-label={label}>
      {options.map((option, index) => {
        const selected = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={selected}
            tabIndex={selected ? 0 : -1}
            className="segmented-option"
            onClick={() => onChange(option.value)}
            onKeyDown={(event) => onKeyDown(event, index)}
          >
            {selected && (
              <motion.span
                layoutId={thumb}
                className="segmented-thumb"
                transition={spring}
              />
            )}
            <span className="segmented-label">{option.label}</span>
          </button>
        );
      })}
    </div>
  );
}

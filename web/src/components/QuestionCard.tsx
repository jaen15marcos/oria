import { motion } from "motion/react";
import { useEffect, useId, useRef, type ReactNode } from "react";
import { useSpring } from "../motion";
import { Button } from "./Button";
import "./QuestionCard.css";

export type QuestionOption<T extends string> = { value: T; label: string };

export type QuestionCardProps<T extends string> = {
  step: number;
  total?: number;
  question: string;
  options: QuestionOption<T>[];
  value: T | null;
  onChange: (value: T) => void;
  onContinue: () => void;
  continueLabel?: string;
  /**
   * Changing an answer later, from the settings: no progress and no count (there is no
   * flow to be part of), the question is the page's title, and the action saves.
   */
  editing?: boolean;
  /** Only the completion screen sets this; it is the one place the bar is full. */
  complete?: boolean;
  /** The onboarding screen sets this: the step is then the page title too (spec 3.3). */
  pageTitle?: boolean;
  /**
   * The heading level of the question: one below the section it stands in, or 1 when the
   * question is the page (`pageTitle`).
   */
  level?: 1 | 2 | 3;
  /** One line under the question: what the answer unlocks (spec 3.3, "give, then take"). */
  lead?: string;
  /** More controls after the options, such as a picker. */
  children?: ReactNode;
  /** Quieter ways on, under the one primary action: a note, plain buttons. */
  after?: ReactNode;
  /** Whether Continue is enabled; by default, once an option is chosen. */
  canContinue?: boolean;
  /** While the answer is being saved: Continue is disabled. */
  busy?: boolean;
  /**
   * Moves focus to the question when the card appears, so keyboard and screen-reader users
   * start at the new question, not at the top of the page.
   */
  focusOnShow?: boolean;
};

const START = 15;

/**
 * The progress rule of spec 3.3: the bar starts at 15% (the account exists), is never empty,
 * rises with every step and is full only at completion.
 */
export function questionProgress(
  step: number,
  total: number,
  complete: boolean,
): number {
  if (complete) return 100;
  // Numbers that make no sense show the start, never an empty or a full bar.
  if (!Number.isFinite(total) || total < 1) return START;
  const done = Math.min(Math.max(Number.isNaN(step) ? 1 : step, 1), total) - 1;
  return START + ((100 - START) * done) / total;
}

export function QuestionCard<T extends string>({
  step,
  total = 10,
  question,
  options,
  value,
  onChange,
  onContinue,
  continueLabel,
  editing = false,
  complete = false,
  pageTitle = false,
  level,
  lead,
  children,
  after,
  canContinue,
  busy = false,
  focusOnShow = false,
}: QuestionCardProps<T>) {
  const id = useId();
  // On a screen of its own the question is the page's one main heading.
  const Heading = `h${level ?? (pageTitle ? 1 : 2)}` as const;
  const transition = useSpring();
  const progress = questionProgress(step, total, complete);
  const position = `Step ${step} of ${total}`;
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    if (focusOnShow) heading.current?.focus();
    // Only when the card appears: a re-render must not move focus.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <section className="question" aria-labelledby={id}>
      {pageTitle && <title>{editing ? question : position}</title>}
      {!editing && (
        <div
          className="question-bar"
          role="progressbar"
          aria-label="Progress"
          aria-valuenow={Math.round(progress)}
          aria-valuemin={0}
          aria-valuemax={100}
        >
          <motion.div
            className="question-bar-value"
            initial={false}
            animate={{ width: `${progress}%` }}
            transition={transition}
          />
        </div>
      )}
      <Heading
        className="question-heading"
        id={id}
        ref={heading}
        tabIndex={focusOnShow ? -1 : undefined}
      >
        {/* At completion the count has done its work: kept for screen readers only. */}
        {!editing && (
          <span className={complete ? "visually-hidden" : "question-step"}>
            {position}
          </span>
        )}
        <span className="question-text">{question}</span>
      </Heading>
      {lead !== undefined && <p className="question-lead">{lead}</p>}
      {options.length > 0 && (
        <div
          className="question-options"
          role="radiogroup"
          aria-labelledby={id}
        >
          {options.map((option) => (
            <label key={option.value} className="question-option">
              <input
                type="radio"
                name={id}
                value={option.value}
                checked={option.value === value}
                onChange={() => onChange(option.value)}
              />
              {option.label}
            </label>
          ))}
        </div>
      )}
      {children}
      <Button
        variant="primary"
        disabled={busy || !(canContinue ?? value !== null)}
        onClick={onContinue}
      >
        {continueLabel ?? (editing ? "Save" : "Continue")}
      </Button>
      {after}
    </section>
  );
}

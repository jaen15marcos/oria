import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { QuestionCard, questionProgress } from "./QuestionCard";
import css from "./QuestionCard.css?raw";

it("sets the question in its own style, from the left, over roomy options", () => {
  // On the page itself: no panel around it, and nothing centred.
  expect(css).toContain(
    ".question {\n  display: grid;\n  gap: var(--space-32);\n}",
  );
  expect(css).not.toContain("text-align: center");
  expect(css).toMatch(
    /\.question-text \{\n  font: var\(--font-question\);\n  letter-spacing: var\(--tracking-question\);/,
  );
  expect(css).toMatch(/\.question-option \{[^}]*min-height: var\(--row\);/);
  expect(css).toMatch(
    /\.question-option \{[^}]*background: var\(--color-surface\);/,
  );
  // The chosen answer is the inverse of the page, and its mark follows.
  expect(css).toContain(
    ".question-option:has(:checked) {\n  background: var(--color-tint-fill);\n  color: var(--color-on-tint);\n}",
  );
  expect(css).toContain(
    ".question-option:has(:checked) input {\n  accent-color: var(--color-on-tint);\n}",
  );
  // The one primary action: full width on a phone, a pill at the start above (the token).
  expect(css).toContain(
    ".question > .button-primary {\n  justify-self: var(--action-justify);\n}",
  );
  // A radio is never squeezed by a label of two lines.
  expect(css).toMatch(/\.question-option input \{[^}]*flex: none;/);
});

const options = [
  { value: "now", label: "Applying now" },
  { value: "selective", label: "Open but selective" },
  { value: "later", label: "Planning ahead" },
];
const onContinue = vi.fn();

function Card({
  step = 1,
  complete = false,
  pageTitle = false,
  level,
}: {
  step?: number;
  complete?: boolean;
  pageTitle?: boolean;
  level?: 2 | 3;
}) {
  const [value, setValue] = useState<string | null>(null);
  return (
    <QuestionCard
      step={step}
      question="Where are you in your search?"
      options={options}
      value={value}
      onChange={setValue}
      onContinue={onContinue}
      complete={complete}
      pageTitle={pageTitle}
      level={level}
    />
  );
}

const bar = () =>
  Number(screen.getByRole("progressbar").getAttribute("aria-valuenow"));

it("says Step N of 10 in the heading and in the page title", () => {
  render(<Card step={3} pageTitle />);
  // On a screen of its own, the question is the page's one main heading.
  const heading = screen.getByRole("heading", { level: 1 });
  expect(heading.textContent).toBe("Step 3 of 10Where are you in your search?");
  expect(document.title).toBe("Step 3 of 10");
});

it("offers the options as one radio group named by the question", () => {
  render(<Card />);
  const group = screen.getByRole("radiogroup");
  expect(group.getAttribute("aria-labelledby")).toBe(
    screen.getByRole("heading").id,
  );
  const radios = screen.getAllByRole("radio") as HTMLInputElement[];
  expect(radios).toHaveLength(3);
  expect(new Set(radios.map((radio) => radio.name)).size).toBe(1);
  expect(radios.map((radio) => radio.checked)).toEqual([false, false, false]);
});

it("keeps the one primary action disabled until an option is chosen", () => {
  onContinue.mockClear();
  render(<Card />);
  const action = screen.getByRole("button", {
    name: "Continue",
  }) as HTMLButtonElement;
  expect(screen.getAllByRole("button")).toHaveLength(1);
  expect(action.className).toContain("button-primary");
  expect(action.disabled).toBe(true);
  fireEvent.click(screen.getByRole("radio", { name: "Open but selective" }));
  expect(
    (
      screen.getByRole("radio", {
        name: "Open but selective",
      }) as HTMLInputElement
    ).checked,
  ).toBe(true);
  expect(action.disabled).toBe(false);
  fireEvent.click(action);
  expect(onContinue).toHaveBeenCalledTimes(1);
});

it("starts the bar at 15%, never empty, and reaches 100% only at completion", () => {
  expect(questionProgress(1, 10, false)).toBe(15);
  let before = 0;
  for (let step = 1; step <= 10; step++) {
    const now = questionProgress(step, 10, false);
    expect(now).toBeGreaterThan(before);
    expect(now).toBeLessThan(100);
    before = now;
  }
  expect(questionProgress(10, 10, true)).toBe(100);
  expect(questionProgress(0, 10, false)).toBe(15);
  expect(questionProgress(99, 10, false)).toBeLessThan(100);
  // Never empty and never full by accident, whatever numbers arrive.
  for (const [step, total] of [
    [Number.NaN, 10],
    [3, Number.NaN],
    [3, 0],
    [3, -2],
    [Number.POSITIVE_INFINITY, 10],
    [3, Number.POSITIVE_INFINITY],
  ] as const) {
    const now = questionProgress(step, total, false);
    expect(now).toBeGreaterThanOrEqual(15);
    expect(now).toBeLessThan(100);
  }

  const { unmount } = render(<Card step={1} />);
  expect(bar()).toBe(15);
  unmount();
  render(<Card step={10} complete />);
  expect(bar()).toBe(100);
});

it("leaves the page title alone unless the screen asks for it, and takes a heading level", () => {
  document.title = "Component gallery";
  render(<Card step={4} level={3} />);
  expect(document.title).toBe("Component gallery");
  expect(document.querySelector("title")?.textContent).not.toBe("Step 4 of 10");
  expect(screen.getByRole("heading", { level: 3 }).textContent).toContain(
    "Step 4 of 10",
  );
});

it("draws the progress bar as a rounded track inside the card, not a stripe on its edge", () => {
  expect(css).toContain(
    ".question-bar {\n  height: var(--progress-bar);\n  border-radius: var(--radius-pill);\n  background: var(--color-fill);\n  overflow: hidden;\n}",
  );
  expect(css).not.toContain("position: absolute");
});

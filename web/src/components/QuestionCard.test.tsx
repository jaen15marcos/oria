import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { QuestionCard, questionProgress } from "./QuestionCard";
import css from "./QuestionCard.css?raw";

it("sets the question in its own style, centred, over roomy options", () => {
  expect(css).toContain(
    ".question-heading {\n  display: grid;\n  gap: var(--space-8);\n  text-align: center;\n}",
  );
  expect(css).toContain(
    ".question-text {\n  font: var(--font-question);\n  letter-spacing: var(--tracking-question);\n}",
  );
  expect(css).toContain(
    ".question-options {\n  display: grid;\n  gap: var(--space-12);\n}",
  );
  expect(css).toMatch(
    /\.question-option \{[^}]*min-height: calc\(var\(--target\) \+ var\(--space-12\)\);/,
  );
  expect(css).toContain(".question > .button {\n  justify-self: center;\n}");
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
}: {
  step?: number;
  complete?: boolean;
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
    />
  );
}

const bar = () =>
  Number(screen.getByRole("progressbar").getAttribute("aria-valuenow"));

it("says Step N of 10 in the heading and in the page title", () => {
  render(<Card step={3} />);
  const heading = screen.getByRole("heading");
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

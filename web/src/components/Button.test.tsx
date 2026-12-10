import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { Button } from "./Button";
import css from "./Button.css?raw";

const rule = (selector: string) => {
  const start = css.indexOf(`${selector} {\n`);
  if (start < 0) throw new Error(`Button.css has no rule ${selector}`);
  return css
    .slice(start + selector.length + 3, css.indexOf("}", start))
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
};

it("is a pill of the measured size, with the button type style", () => {
  const base = rule(".button");
  expect(base).toContain("min-height: var(--target);");
  expect(base).toContain("padding: var(--button-pad-y) var(--button-pad-x);");
  expect(base).toContain("border-radius: var(--radius-pill);");
  expect(base).toContain("border: var(--pixel) solid transparent;");
  expect(base).toContain("font: var(--font-button);");
  expect(base).toContain("color: var(--color-tint-text);");
});

it("fills the primary and outlines the secondary in its own text colour", () => {
  expect(rule(".button-primary")).toEqual([
    "background: var(--color-tint-fill);",
    "color: var(--color-on-tint);",
  ]);
  expect(rule(".button-secondary")).toEqual(["border-color: currentColor;"]);
  expect(rule(".button-destructive")).toEqual([
    "color: var(--color-destructive-text);",
  ]);
  expect(rule(".button-primary:active:not(:disabled)")).toEqual([
    "background: var(--color-tint-fill-pressed);",
  ]);
});

it("sets a plain button's words on the edge of what is around them", () => {
  // The padding stays, so the focus ring clears the letters; the margin takes it back.
  expect(rule(".button-plain")).toEqual([
    "padding-inline: var(--space-8);",
    "margin-inline: calc(-1 * var(--space-8));",
  ]);
});

it("changes colour under a pointer only where the device hovers", () => {
  const start = css.indexOf("@media (hover: hover) {");
  const hover = css.slice(start, css.indexOf("\n}\n", start));
  expect(start).toBeGreaterThan(0);
  expect(css.replace(hover, "")).not.toContain(":hover");
  expect(hover).toContain(
    ".button-primary:hover:not(:disabled) {\n    background: var(--color-tint-fill-hover);",
  );
  expect(hover).toContain(
    ".button-secondary:not(.button-destructive):hover:not(:disabled) {\n    border-color: var(--color-tint-fill-hover);\n    background: var(--color-tint-fill-hover);\n    color: var(--color-on-tint);",
  );
});

it.each(["primary", "secondary", "plain"] as const)(
  "renders the %s role as a button",
  (variant) => {
    render(<Button variant={variant}>Continue</Button>);
    const button = screen.getByRole("button", { name: "Continue" });
    expect(button.className).toBe(`button button-${variant}`);
    expect(button.getAttribute("type")).toBe("button");
  },
);

it("calls onClick, and not when disabled", () => {
  const onClick = vi.fn();
  const { rerender } = render(
    <Button variant="primary" onClick={onClick}>
      Send
    </Button>,
  );
  fireEvent.click(screen.getByRole("button"));
  expect(onClick).toHaveBeenCalledTimes(1);
  rerender(
    <Button variant="primary" onClick={onClick} disabled>
      Send
    </Button>,
  );
  expect((screen.getByRole("button") as HTMLButtonElement).disabled).toBe(true);
  fireEvent.click(screen.getByRole("button"));
  expect(onClick).toHaveBeenCalledTimes(1);
});

it("marks a destructive action, which is never the primary", () => {
  render(
    <Button variant="plain" destructive>
      Delete account
    </Button>,
  );
  expect(screen.getByRole("button").className).toBe(
    "button button-plain button-destructive",
  );
  // @ts-expect-error a destructive action is never the primary (skills/apple-ui/components.md)
  render(<Button variant="primary" destructive />);
});

it("pulses once when the action succeeds", () => {
  const { rerender } = render(<Button variant="primary">Save</Button>);
  const button = screen.getByRole("button");
  expect(button.dataset.pulsed).toBeUndefined();
  rerender(
    <Button variant="primary" succeeded>
      Save
    </Button>,
  );
  expect(button.dataset.pulsed).toBe("true");
});

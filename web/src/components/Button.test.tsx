import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { Button, ButtonLink } from "./Button";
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

it("is a pill a full target tall, with the button type style", () => {
  const base = rule(".button");
  expect(base).toContain("min-height: var(--target);");
  expect(base).toContain("padding: 0 var(--button-pad-x);");
  expect(base).toContain("border-radius: var(--radius-pill);");
  expect(base).toContain("border: 0;");
  expect(base).toContain("font: var(--font-button);");
  expect(base).toContain("color: var(--color-label);");
  // A long label, or very large text, wraps inside the pill: it never runs off the screen.
  expect(base).toContain("max-width: 100%;");
  expect(css).not.toContain("white-space: nowrap");
});

it("makes the primary the inverse of the page and the secondary a raised grey", () => {
  expect(rule(".button-primary")).toEqual([
    "background: var(--color-tint-fill);",
    "color: var(--color-on-tint);",
  ]);
  // A sheet, which is that grey in the dark, hands the button its own surface.
  expect(rule(".button-secondary")).toEqual([
    "background: var(--button-surface, var(--color-surface));",
  ]);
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
    ".button-secondary:hover:not(:disabled),\n  .button-plain:hover:not(:disabled) {\n    opacity: var(--dim-hover);",
  );
});

it("has a larger pill for a hero and a small one for a bar that is still a full target", () => {
  expect(rule(".button-large")).toContain("min-height: var(--button-large);");
  expect(rule(".button-small")).toContain("min-height: var(--button-small);");
  // The small pill is 32 to the eye; its ::after reaches a full target under a finger.
  expect(rule(".button-small::after")).toContain(
    "inset: calc((var(--button-small) - var(--target)) / 2) 0;",
  );
  render(
    <Button variant="primary" size="large">
      Create your account
    </Button>,
  );
  expect(screen.getByRole("button").className).toBe(
    "button button-primary button-large",
  );
});

it("gives a press and a hover no movement for people who ask for less", () => {
  const start = css.indexOf("@media (prefers-reduced-motion: reduce) {");
  expect(start).toBeGreaterThan(0);
  const reduced = css.slice(start);
  expect(reduced).toContain(".button {\n    transition: none;");
  expect(reduced).toContain("scale: none;");
});

it("draws a link to a screen as a button, and goes there without a reload", () => {
  window.history.replaceState(null, "", "/");
  render(
    <ButtonLink variant="primary" size="small" to="/sign-in">
      Sign in
    </ButtonLink>,
  );
  const link = screen.getByRole("link", { name: "Sign in" });
  expect(link.className).toBe("button button-primary button-small");
  expect(link.getAttribute("href")).toBe("/sign-in");
  fireEvent.click(link);
  expect(window.location.pathname).toBe("/sign-in");
  window.history.replaceState(null, "", "/");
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

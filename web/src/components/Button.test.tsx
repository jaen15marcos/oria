import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { Button } from "./Button";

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

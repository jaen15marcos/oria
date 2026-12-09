import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { EmptyState } from "./EmptyState";

it("says what will appear, gives one line of help and exactly one action", () => {
  const onClick = vi.fn();
  render(
    <EmptyState
      icon={<svg data-testid="icon" />}
      title="No applications yet"
      help="Approve a match and it will appear here."
      action={{ label: "See matches", onClick }}
    />,
  );
  expect(
    screen.getByRole("heading", { name: "No applications yet" }),
  ).toBeTruthy();
  expect(
    screen.getByText("Approve a match and it will appear here."),
  ).toBeTruthy();
  expect(
    screen.getByTestId("icon").parentElement?.getAttribute("aria-hidden"),
  ).toBe("true");
  const buttons = screen.getAllByRole("button");
  expect(buttons).toHaveLength(1);
  fireEvent.click(buttons[0] as HTMLElement);
  expect(onClick).toHaveBeenCalledTimes(1);
});

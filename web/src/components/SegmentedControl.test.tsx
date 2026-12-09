import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { SegmentedControl } from "./SegmentedControl";

const options = [
  { value: "weekly", label: "Weekly" },
  { value: "monthly", label: "Monthly" },
  { value: "yearly", label: "Yearly" },
];

function Control() {
  const [value, setValue] = useState("weekly");
  return (
    <SegmentedControl
      label="Billing period"
      options={options}
      value={value}
      onChange={setValue}
    />
  );
}

const checked = () =>
  screen
    .getAllByRole("radio")
    .map((radio) => radio.getAttribute("aria-checked") === "true");
const tabStops = () =>
  screen.getAllByRole("radio").map((radio) => radio.tabIndex);

it("is a radio group with one checked option, the only one in the tab order", () => {
  render(<Control />);
  expect(
    screen.getByRole("radiogroup", { name: "Billing period" }),
  ).toBeTruthy();
  expect(checked()).toEqual([true, false, false]);
  expect(tabStops()).toEqual([0, -1, -1]);
});

it("selects on click", () => {
  render(<Control />);
  fireEvent.click(screen.getByRole("radio", { name: "Monthly" }));
  expect(checked()).toEqual([false, true, false]);
  expect(tabStops()).toEqual([-1, 0, -1]);
});

it("moves the selection and the focus with the arrow keys, wrapping at the ends", () => {
  render(<Control />);
  const press = (key: string) =>
    fireEvent.keyDown(document.activeElement as Element, { key });
  screen.getByRole("radio", { name: "Weekly" }).focus();

  press("ArrowRight");
  expect(checked()).toEqual([false, true, false]);
  expect(document.activeElement).toBe(
    screen.getByRole("radio", { name: "Monthly" }),
  );
  press("ArrowDown");
  press("ArrowRight");
  expect(checked()).toEqual([true, false, false]);
  press("ArrowLeft");
  expect(checked()).toEqual([false, false, true]);
  expect(document.activeElement).toBe(
    screen.getByRole("radio", { name: "Yearly" }),
  );
  press("ArrowUp");
  expect(checked()).toEqual([false, true, false]);
  press("a");
  expect(checked()).toEqual([false, true, false]);
});

it.each([1, 5])("refuses %d options", (count) => {
  const many = Array.from({ length: count }, (_, i) => ({
    value: `${i}`,
    label: `Option ${i}`,
  }));
  const quiet = vi.spyOn(console, "error").mockImplementation(() => undefined);
  expect(() =>
    render(
      <SegmentedControl
        label="x"
        options={many}
        value="0"
        onChange={() => undefined}
      />,
    ),
  ).toThrow("2 to 4 options");
  quiet.mockRestore();
});

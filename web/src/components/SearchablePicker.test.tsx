import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { SearchablePicker } from "./SearchablePicker";
import css from "./SearchablePicker.css?raw";

const roles = [
  "Data scientist",
  "Machine learning engineer",
  "Software engineer",
  "Product manager",
];
const waitlist = vi.fn();

function Picker() {
  const [value, setValue] = useState<string | null>(null);
  return (
    <>
      <SearchablePicker
        label="Role"
        options={roles}
        value={value}
        onChange={setValue}
        noMatch={{
          message: "The beta supports Tech, Finance and Accounting",
          label: "Join the waitlist",
          onClick: waitlist,
        }}
      />
      <output>{value ?? "nothing"}</output>
    </>
  );
}

const input = () =>
  screen.getByRole("combobox", { name: "Role" }) as HTMLInputElement;
const type = (value: string) =>
  fireEvent.change(input(), { target: { value } });
const press = (key: string) => fireEvent.keyDown(input(), { key });
const options = () =>
  screen.queryAllByRole("option").map((option) => option.textContent);
const chosen = () => screen.getByRole("status", { hidden: true }).textContent;

it("follows the combobox pattern: closed at rest, a listbox when focused", () => {
  render(<Picker />);
  expect(input().getAttribute("aria-expanded")).toBe("false");
  expect(input().getAttribute("aria-autocomplete")).toBe("list");
  expect(screen.queryByRole("listbox")).toBeNull();

  fireEvent.focus(input());
  expect(input().getAttribute("aria-expanded")).toBe("true");
  expect(input().getAttribute("aria-controls")).toBe(
    screen.getByRole("listbox", { name: "Role" }).id,
  );
  expect(options()).toEqual(roles);
  expect(input().hasAttribute("aria-activedescendant")).toBe(false);
});

it("filters as you type, ignoring case", () => {
  render(<Picker />);
  type("ENGINEER");
  expect(options()).toEqual(["Machine learning engineer", "Software engineer"]);
});

it("chooses with the arrow keys and Enter", () => {
  render(<Picker />);
  type("engineer");
  press("ArrowDown");
  const first = screen.getByRole("option", {
    name: "Machine learning engineer",
  });
  expect(input().getAttribute("aria-activedescendant")).toBe(first.id);
  expect(first.getAttribute("aria-selected")).toBe("true");
  press("ArrowDown");
  press("ArrowDown"); // wraps to the first
  press("ArrowUp"); // wraps to the last
  expect(input().getAttribute("aria-activedescendant")).toBe(
    screen.getByRole("option", { name: "Software engineer" }).id,
  );
  press("Enter");
  expect(chosen()).toBe("Software engineer");
  expect(input().value).toBe("Software engineer");
  expect(screen.queryByRole("listbox")).toBeNull();
  expect(input().getAttribute("aria-expanded")).toBe("false");
});

it("Enter with nothing active chooses nothing; ArrowDown opens a closed list", () => {
  render(<Picker />);
  type("data");
  press("Enter");
  expect(chosen()).toBe("nothing");
  press("Escape");
  expect(screen.queryByRole("listbox")).toBeNull();
  press("ArrowDown");
  expect(options()).toEqual(["Data scientist"]);
});

it("chooses with the pointer", () => {
  render(<Picker />);
  fireEvent.focus(input());
  fireEvent.mouseDown(screen.getByRole("option", { name: "Product manager" }));
  expect(chosen()).toBe("Product manager");
  expect(screen.queryByRole("listbox")).toBeNull();
});

it("typing after a choice clears the choice", () => {
  render(<Picker />);
  type("data");
  press("ArrowDown");
  press("Enter");
  expect(chosen()).toBe("Data scientist");
  type("Data scientis");
  expect(chosen()).toBe("nothing");
});

it("closes on Escape and when focus leaves the picker", () => {
  render(<Picker />);
  fireEvent.focus(input());
  press("Escape");
  expect(screen.queryByRole("listbox")).toBeNull();
  fireEvent.focus(input());
  expect(screen.queryByRole("listbox")).not.toBeNull();
  fireEvent.blur(input(), { relatedTarget: document.body });
  expect(screen.queryByRole("listbox")).toBeNull();
});

it("no match shows one row with the reason and exactly one action", () => {
  render(<Picker />);
  type("plumber");
  expect(screen.queryByRole("listbox")).toBeNull();
  expect(input().getAttribute("aria-expanded")).toBe("false");
  expect(
    screen.getByText("The beta supports Tech, Finance and Accounting"),
  ).toBeTruthy();
  const action = screen.getByRole("button", { name: "Join the waitlist" });
  // Moving focus from the field to the action must not close the row.
  fireEvent.blur(input(), { relatedTarget: action });
  fireEvent.click(screen.getByRole("button", { name: "Join the waitlist" }));
  expect(waitlist).toHaveBeenCalledTimes(1);
  press("ArrowDown");
  press("Enter");
  expect(chosen()).toBe("nothing");
});

it("keeps the list out of the tab order and closes it when focus leaves the picker", () => {
  render(<Picker />);
  fireEvent.focus(input());
  const list = screen.getByRole("listbox");
  expect(list.getAttribute("tabindex")).toBe("-1");
  // Focus can still land on the list (a press on its scrollbar); leaving it closes it.
  fireEvent.blur(list, { relatedTarget: document.body });
  expect(screen.queryByRole("listbox")).toBeNull();
  expect(input().getAttribute("aria-expanded")).toBe("false");
});

it("draws one focus ring, on the field: the input inside never draws its own", () => {
  expect(css).toContain(".picker-input:focus-visible {\n  outline: none;\n}");
  expect(css).toContain(
    ".picker-field:focus-within {\n  outline: var(--focus-ring) solid var(--color-tint);",
  );
});

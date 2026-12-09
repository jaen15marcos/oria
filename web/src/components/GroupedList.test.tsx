import { fireEvent, render, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { GroupedList, GroupedListRow } from "./GroupedList";
import css from "./GroupedList.css?raw";

it("shows a header and rows; a row that navigates is a link with a chevron", () => {
  const onClick = vi.fn();
  render(
    <GroupedList header="Account">
      <GroupedListRow title="Profile" detail="80% complete" href="/profile" />
      <GroupedListRow title="Sign out" onClick={onClick} />
      <GroupedListRow title="Version" detail="1.0" />
    </GroupedList>,
  );
  expect(screen.getByRole("heading", { name: "Account" })).toBeTruthy();
  const list = screen.getByRole("list", { name: "Account" });
  const rows = within(list).getAllByRole("listitem");
  expect(rows).toHaveLength(3);

  const link = within(rows[0] as HTMLElement).getByRole("link", {
    name: "Profile 80% complete",
  });
  expect(link.getAttribute("href")).toBe("/profile");
  expect(link.querySelector("svg")?.getAttribute("aria-hidden")).toBe("true");

  const button = within(rows[1] as HTMLElement).getByRole("button", {
    name: "Sign out",
  });
  expect(button.querySelector("svg")).toBeNull();
  fireEvent.click(button);
  expect(onClick).toHaveBeenCalledTimes(1);

  expect(within(rows[2] as HTMLElement).queryByRole("link")).toBeNull();
  expect(within(rows[2] as HTMLElement).queryByRole("button")).toBeNull();
  expect((rows[2] as HTMLElement).textContent).toBe("Version 1.0");
});

it("works without a header", () => {
  render(
    <GroupedList>
      <GroupedListRow title="Only row" />
    </GroupedList>,
  );
  expect(screen.queryByRole("heading")).toBeNull();
  expect(screen.getAllByRole("listitem")).toHaveLength(1);
});

it("takes the heading level of the place it stands in", () => {
  const { unmount } = render(
    <GroupedList header="Account">
      <GroupedListRow title="Version" />
    </GroupedList>,
  );
  expect(screen.getByRole("heading", { level: 2 })).toBeTruthy();
  unmount();
  render(
    <GroupedList header="Account" level={3}>
      <GroupedListRow title="Version" />
    </GroupedList>,
  );
  expect(screen.getByRole("heading", { level: 3 })).toBeTruthy();
});

it("shows a row that acts in the signal colour, so it is not mistaken for a fact", () => {
  expect(css).toContain(
    "button.grouped-row .grouped-title {\n  color: var(--color-tint-text);\n}",
  );
});

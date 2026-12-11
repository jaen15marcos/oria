import { fireEvent, render, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { GroupedList, GroupedListRow, GroupedListSwitch } from "./GroupedList";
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

it("says what a group means in a line under it", () => {
  render(
    <GroupedList header="Emails" footer="One summary every two weeks.">
      <GroupedListRow title="Version" />
    </GroupedList>,
  );
  expect(screen.getByText("One summary every two weeks.")).toBeTruthy();
});

it("has a row that saves a file, a row that cannot be undone, and a switch", () => {
  const onChange = vi.fn();
  const onDelete = vi.fn();
  render(
    <GroupedList>
      <GroupedListRow title="Download my data" href="/export" download />
      <GroupedListRow title="Delete account" destructive onClick={onDelete} />
      <GroupedListRow title="Sign out" disabled onClick={onDelete} />
      <GroupedListSwitch title="Email me" checked={false} onChange={onChange} />
    </GroupedList>,
  );
  // Saving a file opens no screen: no chevron.
  const download = screen.getByRole("link", { name: "Download my data" });
  expect(download.hasAttribute("download")).toBe(true);
  expect(download.querySelector("svg")).toBeNull();

  const remove = screen.getByRole("button", { name: "Delete account" });
  expect(remove.hasAttribute("data-destructive")).toBe(true);
  expect(css).toContain(
    "button.grouped-row[data-destructive] .grouped-title {\n  color: var(--color-destructive-text);\n}",
  );
  fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
  expect(onDelete).not.toHaveBeenCalled();

  // The whole row is the switch's label.
  const toggle = screen.getByRole("switch", { name: "Email me" });
  fireEvent.click(screen.getByText("Email me"));
  expect(onChange).toHaveBeenCalledWith(true);
  expect((toggle as HTMLInputElement).checked).toBe(false);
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

it("sets a row that acts in the heavier weight, so it is not mistaken for a fact", () => {
  expect(css).toContain(
    "button.grouped-row .grouped-title,\na.grouped-row[download] .grouped-title {\n  font-weight: var(--weight-emphasis);\n}",
  );
});

it("turns the switch into the inverse of the page when it is on", () => {
  expect(css).toContain(
    ".grouped-switch:checked {\n  background: var(--color-tint-fill);\n}",
  );
  expect(css).toMatch(
    /\.grouped-switch:checked::after \{[^}]*background: var\(--color-on-tint\);/,
  );
});

it("opens a screen of this app from a row without loading the page again", () => {
  window.history.replaceState(null, "", "/settings");
  render(
    <GroupedList header="Your answers">
      <GroupedListRow
        title="Pay"
        detail="$100,000 or more"
        href="/settings/answers/7"
      />
    </GroupedList>,
  );
  fireEvent.click(screen.getByRole("link", { name: /Pay/ }));
  expect(window.location.pathname).toBe("/settings/answers/7");
  window.history.replaceState(null, "", "/");
});

it("puts an answer in words under its title, whole, with the chevron beside both", () => {
  render(
    <GroupedList header="Your answers">
      <GroupedListRow
        title="Work status"
        detail="Citizen or permanent resident"
        href="/settings/answers/2"
        stacked
      />
      <GroupedListRow title="Email" detail="ada@example.ca" stacked />
      <GroupedListRow title="Version" detail="1.0" />
    </GroupedList>,
  );
  const link = screen.getByRole("link", {
    name: "Work status Citizen or permanent resident",
  });
  expect(link.className).toBe("grouped-row grouped-row-stacked");
  // A fact that is the person's own is stacked too; any other row keeps one line.
  expect(screen.getByText("Email").closest("li")?.className).toBe(
    "grouped-row grouped-row-stacked",
  );
  expect(screen.getByText("Version").closest("li")?.className).toBe(
    "grouped-row",
  );
  const rule = (selector: string) => {
    const start = css.indexOf(`${selector} {\n`);
    expect(start).toBeGreaterThan(-1);
    return css.slice(start, css.indexOf("}", start));
  };
  // Never cut short: the detail wraps, in its own column under the title.
  expect(rule(".grouped-row-stacked .grouped-detail")).toContain(
    "white-space: normal;",
  );
  expect(rule(".grouped-row-stacked .grouped-detail")).toContain(
    "grid-column: 1;",
  );
  expect(rule(".grouped-row-stacked")).toContain(
    "grid-template-columns: minmax(0, 1fr) auto;",
  );
  expect(rule(".grouped-row-stacked .grouped-chevron")).toContain(
    "grid-row: 1 / span 2;",
  );
});

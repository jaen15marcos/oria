import { render, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { AppShell, type AppShellItem } from "./AppShell";

const items: AppShellItem[] = [
  { label: "Matches", href: "/matches", icon: <svg /> },
  {
    label: "Applications",
    href: "/applications",
    icon: <svg />,
    current: true,
  },
  { label: "Practice", href: "/practice", icon: <svg /> },
];

it("renders one navigation with the items in order and the current one marked", () => {
  render(
    <AppShell label="Main" items={items}>
      <p>Page</p>
    </AppShell>,
  );
  const links = within(
    screen.getByRole("navigation", { name: "Main" }),
  ).getAllByRole("link");
  expect(links.map((link) => link.textContent)).toEqual([
    "Matches",
    "Applications",
    "Practice",
  ]);
  expect(links.map((link) => link.getAttribute("href"))).toEqual([
    "/matches",
    "/applications",
    "/practice",
  ]);
  expect(links.map((link) => link.getAttribute("aria-current"))).toEqual([
    null,
    "page",
    null,
  ]);
  expect(within(screen.getByRole("main")).getByText("Page")).toBeTruthy();
});

it.each([2, 6])("refuses %d items", (count) => {
  const many = Array.from({ length: count }, (_, i) => ({
    label: `Item ${i}`,
    href: `/${i}`,
    icon: <svg />,
  }));
  const quiet = vi.spyOn(console, "error").mockImplementation(() => undefined);
  expect(() => render(<AppShell label="Main" items={many} />)).toThrow(
    "3 to 5 items",
  );
  quiet.mockRestore();
});

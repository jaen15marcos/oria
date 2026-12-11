import { render, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { Frame } from "./Frame";
import css from "./Frame.css?raw";

it("frames a screen: its title, the way to the settings, and the other screens", () => {
  render(
    <Frame
      title="Applications"
      current="/applications"
      features={["applications"]}
    >
      <p>Inside</p>
    </Frame>,
  );
  expect(document.title).toBe("Applications");
  expect(
    screen.getByRole("heading", { level: 1, name: "Applications" }),
  ).toBeTruthy();
  expect(
    screen.getByRole("link", { name: "Settings" }).getAttribute("href"),
  ).toBe("/settings");
  const nav = screen.getByRole("navigation", { name: "Main" });
  const links = within(nav).getAllByRole("link");
  expect(
    links.map((link) => [link.textContent, link.getAttribute("href")]),
  ).toEqual([
    ["Matches", "/"],
    ["Your CV", "/cv"],
    ["Applications", "/applications"],
    ["Hiring", "/employer"],
  ]);
  // Only this screen is marked as the current one.
  expect(links.map((link) => link.getAttribute("aria-current"))).toEqual([
    null,
    null,
    "page",
    null,
  ]);
  expect(screen.getByText("Inside").closest(".home-column")).toBeTruthy();
});

it("does not offer a feature that is switched off", () => {
  render(
    <Frame title="Your matches" current="/" features={[]}>
      <p>Inside</p>
    </Frame>,
  );
  const nav = screen.getByRole("navigation", { name: "Main" });
  expect(within(nav).queryByRole("link", { name: "Applications" })).toBeNull();
  expect(within(nav).getAllByRole("link")).toHaveLength(3);
});

it("keeps the navigation on one line that scrolls by itself, each word a full target", () => {
  const nav = css.slice(
    css.indexOf(".main-nav {"),
    css.indexOf("}", css.indexOf(".main-nav {")),
  );
  expect(nav).toContain("overflow-x: auto;");
  const link = css.slice(
    css.indexOf(".main-nav a {"),
    css.indexOf("}", css.indexOf(".main-nav a {")),
  );
  expect(link).toContain("min-height: var(--target);");
  expect(link).toContain("white-space: nowrap;");
  expect(css).toContain('.main-nav a[aria-current="page"]');
});

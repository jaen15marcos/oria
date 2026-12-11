import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { stubIntersections } from "../observers.test-support";
import { SiteHeader } from "./SiteHeader";
import css from "./SiteHeader.css?raw";

const LINKS = [
  { href: "#how", label: "How it works" },
  { href: "#data", label: "Your data" },
];

let view: ReturnType<typeof stubIntersections>;
beforeEach(() => {
  view = stubIntersections();
  window.history.replaceState(null, "", "/");
});
afterEach(() => {
  vi.unstubAllGlobals();
  window.scrollY = 0;
});

/**
 * The menu button as a phone shows it. (The style sheet hides it from tablet width, and
 * jsdom applies that rule at any width.)
 */
function menuButton(header: HTMLElement) {
  const toggle = header.querySelector("button[aria-controls]") as HTMLElement;
  toggle.style.display = "grid";
  expect(within(header).getByRole("button", { name: "Open the menu" })).toBe(
    toggle,
  );
  return toggle;
}

/** The bar over a page with a dark part and a light part, as the first page has. */
function page() {
  const result = render(
    <>
      <SiteHeader links={LINKS} />
      <div data-site-page>
        <section data-site-theme="dark">Hero</section>
        <section data-site-theme="light">Next</section>
      </div>
    </>,
  );
  const header = screen.getByRole("banner");
  const [dark, light] = [
    ...result.container.querySelectorAll<HTMLElement>("[data-site-theme]"),
  ] as [HTMLElement, HTMLElement];
  const content = result.container.querySelector(
    "[data-site-page]",
  ) as HTMLElement;
  return { header, dark, light, content };
}

it("carries the name, the parts of the page and the way in", () => {
  const { header } = page();
  expect(
    within(header)
      .getByRole("link", { name: "oria, first page" })
      .getAttribute("href"),
  ).toBe("/");
  const bar = within(header).getAllByRole("navigation", {
    name: "Parts of this page",
  })[0] as HTMLElement;
  expect(
    within(bar)
      .getAllByRole("link")
      .map((link) => [link.textContent, link.getAttribute("href")]),
  ).toEqual([
    ["How it works", "#how"],
    ["Your data", "#data"],
  ]);
  const signIn = within(header).getByRole("link", { name: "Sign in" });
  expect(signIn.className).toBe("button button-primary button-small");
  fireEvent.click(signIn);
  expect(window.location.pathname).toBe("/sign-in");
});

it("takes the theme of the part of the page under it", () => {
  const { header, dark, light } = page();
  // Over the hero at first: white on dark.
  expect(header.classList.contains("theme-dark")).toBe(true);
  view.show(dark, false);
  view.show(light);
  expect(header.classList.contains("theme-light")).toBe(true);
  expect(header.classList.contains("theme-dark")).toBe(false);
  view.show(light, false);
  view.show(dark);
  expect(header.classList.contains("theme-dark")).toBe(true);
});

it("is clear at the top of the page and solid, with its hairline, once the page scrolls", () => {
  const { header } = page();
  expect(header.dataset.solid).toBe("false");
  act(() => {
    window.scrollY = 120;
    window.dispatchEvent(new Event("scroll"));
  });
  expect(header.dataset.solid).toBe("true");
  expect(css).toContain(
    '.site-header[data-solid="true"] {\n  background: var(--color-background);\n}',
  );
  expect(css).toContain(
    '.site-header[data-solid="true"] .site-bar::after {\n  opacity: 1;\n}',
  );
});

it("opens a menu on a phone: the page behind is inert and still, and the bar turns dark", () => {
  const { header, light, content } = page();
  view.show(light);
  const toggle = menuButton(header);
  const menu = document.getElementById(
    toggle.getAttribute("aria-controls") as string,
  ) as HTMLElement;
  expect(toggle.getAttribute("aria-expanded")).toBe("false");
  expect(menu.hidden).toBe(true);

  fireEvent.click(toggle);
  expect(toggle.getAttribute("aria-expanded")).toBe("true");
  expect(toggle.getAttribute("aria-label")).toBe("Close the menu");
  expect(menu.hidden).toBe(false);
  expect(content.hasAttribute("inert")).toBe(true);
  expect(document.documentElement.dataset.locked).toBe("true");
  expect(header.classList.contains("theme-dark")).toBe(true);
  expect(header.dataset.solid).toBe("true");
  // The parts, and the way to an account.
  expect(
    within(menu)
      .getAllByRole("link", { hidden: true })
      .map((link) => link.textContent),
  ).toEqual(["How it works", "Your data", "Create your account"]);

  fireEvent.click(toggle);
  expect(menu.hidden).toBe(true);
  expect(content.hasAttribute("inert")).toBe(false);
  expect(document.documentElement.dataset.locked).toBeUndefined();
  expect(header.classList.contains("theme-light")).toBe(true);
});

it("closes the menu on Escape, with focus back on its button, and when a part is chosen", () => {
  const { header } = page();
  const toggle = menuButton(header);
  const menu = document.getElementById(
    toggle.getAttribute("aria-controls") as string,
  ) as HTMLElement;
  fireEvent.click(toggle);
  fireEvent.keyDown(document, { key: "a" });
  expect(menu.hidden).toBe(false);
  fireEvent.keyDown(document, { key: "Escape" });
  expect(menu.hidden).toBe(true);
  expect(document.activeElement).toBe(toggle);

  fireEvent.click(toggle);
  fireEvent.click(
    within(menu).getByRole("link", { name: "Your data", hidden: true }),
  );
  expect(menu.hidden).toBe(true);
});

it("closes the menu when the window grows to where the style sheet hides its button", () => {
  const { header } = page();
  const toggle = menuButton(header);
  fireEvent.click(toggle);
  // Still a phone: a resize alone changes nothing.
  act(() => void window.dispatchEvent(new Event("resize")));
  expect(toggle.getAttribute("aria-expanded")).toBe("true");
  toggle.style.display = "none";
  act(() => void window.dispatchEvent(new Event("resize")));
  expect(toggle.getAttribute("aria-expanded")).toBe("false");
});

it("shows the parts in the bar from tablet width, and the menu button only below it", () => {
  const start = css.indexOf("@media (min-width: 768px) {");
  expect(start).toBeGreaterThan(-1);
  const tablet = css.slice(start, css.indexOf("\n}\n", start));
  expect(tablet).toContain(".site-links {\n    display: flex;");
  expect(tablet).toContain(".site-toggle,\n  .site-menu {\n    display: none;");
  expect(css).toMatch(/\.site-links \{\n  display: none;/);
  // The button is a full target under a finger.
  expect(css).toMatch(
    /\.site-toggle \{[^}]*width: var\(--target\);\n  height: var\(--target\);/,
  );
});

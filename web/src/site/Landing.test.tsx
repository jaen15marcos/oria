import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { stubIntersections } from "../observers.test-support";
import { Landing } from "./Landing";
import css from "./Landing.css?raw";

beforeEach(() => {
  stubIntersections();
  window.history.replaceState(null, "", "/");
});
afterEach(() => vi.unstubAllGlobals());

it("says what the product does under one headline, with one way in", () => {
  render(<Landing />);
  expect(document.title).toBe("oria: the roles that fit you, and why");
  const headline = screen.getByRole("heading", { level: 1 });
  expect(headline.textContent).toBe("The world is for the brave.");
  // Two lines at every width: the break is written, not left to the window.
  expect(headline.querySelectorAll("span")).toHaveLength(2);
  const main = screen.getByRole("main");
  const ways = within(main).getAllByRole("link", {
    name: "Create your account",
  });
  // In the hero and again at the foot of the page.
  expect(ways).toHaveLength(2);
  for (const way of ways) expect(way.getAttribute("href")).toBe("/sign-up");
  fireEvent.click(ways[0] as HTMLElement);
  expect(window.location.pathname).toBe("/sign-up");
});

it("has a part for every link of the bar, each with its heading", () => {
  const { container } = render(<Landing />);
  const bar = within(screen.getByRole("banner")).getAllByRole("navigation", {
    name: "Parts of this page",
  })[0] as HTMLElement;
  const targets = within(bar)
    .getAllByRole("link")
    .map((link) => link.getAttribute("href") as string);
  expect(targets).toEqual(["#how", "#reasons", "#data"]);
  for (const target of targets) {
    const part = container.querySelector(target);
    expect(part, target).not.toBeNull();
    expect(part?.querySelector("h2"), target).not.toBeNull();
  }
  // The headings of the page itself: a picture's inside is inert, so not read out.
  expect(
    within(screen.getByRole("main"))
      .getAllByRole("heading", { level: 2 })
      .filter((heading) => !heading.closest("[inert]"))
      .map((heading) => heading.textContent),
  ).toEqual([
    "Ten questions. Then your agent goes to work.",
    "Every match comes with a reason.",
    "What you give stays yours.",
  ]);
  // A link from the bar lands clear of the bar.
  expect(css).toContain(
    ".part[id] {\n  scroll-margin-top: calc(var(--bar) + var(--space-32));\n}",
  );
});

it("goes to the part a link names when the page opens on it", () => {
  const scrolled: string[] = [];
  const original = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = function (this: Element) {
    scrolled.push(this.id);
  };
  try {
    window.history.replaceState(null, "", "/#data");
    render(<Landing />);
    expect(scrolled).toEqual(["data"]);
    // A name that is no part of the page is left alone.
    window.history.replaceState(null, "", "/#nowhere");
    render(<Landing />);
    expect(scrolled).toEqual(["data"]);
  } finally {
    Element.prototype.scrollIntoView = original;
  }
});

it("tells the bar which parts are dark and which are light", () => {
  const { container } = render(<Landing />);
  const parts = [
    ...container.querySelectorAll<HTMLElement>("[data-site-theme]"),
  ];
  expect(parts.map((part) => part.dataset.siteTheme)).toEqual([
    "dark",
    "light",
    "dark",
    "light",
    "dark",
    "light",
  ]);
  // Each part carries the class that sets its colours to match.
  for (const part of parts)
    expect(part.classList.contains(`theme-${part.dataset.siteTheme}`)).toBe(
      true,
    );
});

it("shows the three steps one at a time, each with its own screen and words", () => {
  render(<Landing />);
  const steps = screen.getByRole("radiogroup", { name: "The three steps" });
  const chosen = () =>
    within(steps)
      .getAllByRole("radio")
      .find((radio) => radio.getAttribute("aria-checked") === "true")
      ?.textContent;
  expect(chosen()).toBe("Questions");
  expect(
    screen.getByRole("img", { name: /example of a question/ }),
  ).toBeTruthy();
  expect(
    screen.getByRole("heading", { level: 3, name: "One question at a time" }),
  ).toBeTruthy();

  fireEvent.click(within(steps).getByRole("radio", { name: "Your CV" }));
  expect(chosen()).toBe("Your CV");
  expect(
    screen.queryByRole("img", { name: /example of a question/ }),
  ).toBeNull();
  expect(screen.getByRole("img", { name: /CV being read/ })).toBeTruthy();
  expect(
    screen.getByRole("heading", {
      level: 3,
      name: "Your CV becomes the evidence",
    }),
  ).toBeTruthy();

  fireEvent.click(within(steps).getByRole("radio", { name: "Matches" }));
  expect(screen.getByRole("img", { name: /2 roles/ })).toBeTruthy();
  expect(
    screen.getByRole("heading", {
      level: 3,
      name: "Roles that fit, every day",
    }),
  ).toBeTruthy();
});

it("sets one reason as large as a headline, and says it is an example", () => {
  render(<Landing />);
  const reason = screen.getByRole("figure");
  expect(reason.querySelector("blockquote")?.textContent).toMatch(
    /month.end reporting/,
  );
  expect(reason.querySelector("figcaption")?.textContent).toContain(
    "An example, not a real posting.",
  );
});

it("ends with the name, the same links, and the year", () => {
  render(<Landing />);
  const footer = screen.getByRole("contentinfo");
  expect(
    within(footer)
      .getAllByRole("link")
      .map((link) => link.getAttribute("href")),
  ).toEqual(["#how", "#reasons", "#data", "/sign-up", "/sign-in"]);
  expect(footer.textContent).toContain(
    `© ${new Date().getFullYear()} oria. A beta, in Canada.`,
  );
});

it("plays its one entrance and nothing else for people who ask for less motion", () => {
  const start = css.indexOf("@media (prefers-reduced-motion: reduce) {");
  expect(start).toBeGreaterThan(-1);
  const reduced = css.slice(start);
  expect(reduced).toMatch(
    /\.hero-title span,\n  \.hero-lead,\n  \.hero-copy \.button,\n  \.hero-preview,\n  \.stage-screen \{\n    animation: none;/,
  );
  expect(reduced).toContain("scale: none;");
});

it("is one column on a phone and two from tablet width", () => {
  expect(css).toMatch(/\.pair \{\n  display: grid;\n  gap: [^;]+;\n\}/);
  const start = css.indexOf("@media (min-width: 768px) {");
  const tablet = css.slice(start, css.indexOf("\n}\n", start));
  expect(tablet).toContain(
    ".pair {\n    grid-template-columns: repeat(2, minmax(0, 1fr));",
  );
  // Nothing wider than the window ever scrolls it sideways.
  expect(css).toMatch(/\.site \{\n  overflow-x: clip;/);
  // And with the reader's text set very large, the page's one column stays within it.
  expect(css).toMatch(/\.part \{[^}]*grid-template-columns: minmax\(0, 1fr\);/);
  expect(css).toMatch(/\.site \{[^}]*overflow-wrap: break-word;/);
});

import { render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { stubIntersections } from "../observers.test-support";
import { PostingWall } from "./PostingWall";
import css from "./PostingWall.css?raw";

let view: ReturnType<typeof stubIntersections>;
beforeEach(() => {
  view = stubIntersections();
});
afterEach(() => vi.unstubAllGlobals());

const titles = (within?: Element) =>
  [...(within?.querySelectorAll<HTMLElement>("[data-title]") ?? [])].map(
    (span) => span.dataset.title,
  );

const wall = () => {
  const { container } = render(<PostingWall />);
  return container.querySelector(".wall") as HTMLElement;
};

it("is decoration: hidden from assistive technology, and nothing in it takes focus", () => {
  const element = wall();
  expect(element.getAttribute("aria-hidden")).toBe("true");
  expect(element.querySelector("a, button, input, [tabindex]")).toBeNull();
  expect(css).toMatch(/\.wall \{[^}]*pointer-events: none;/);
});

it("writes each row twice, so it can turn without a seam, with the same roles lit in each copy", () => {
  const rows = [...wall().querySelectorAll<HTMLElement>(".wall-row")];
  expect(rows.length).toBeGreaterThan(10);
  for (const [n, row] of rows.entries()) {
    expect(row.style.getPropertyValue("--row")).toBe(String(n));
    const [first, second] = [...row.querySelectorAll(".wall-strip")];
    expect(titles(first)).toEqual(titles(second));
    expect(titles(first).length).toBeGreaterThan(5);
    // One title in three fits, and each has its own moment (its place in the row).
    const lit = (strip?: Element) =>
      [...(strip?.querySelectorAll<HTMLElement>("[data-lit]") ?? [])].map(
        (span) => span.style.getPropertyValue("--n"),
      );
    expect(lit(first)).toHaveLength(3);
    expect(lit(second)).toEqual(lit(first));
    expect(new Set(lit(first)).size).toBe(3);
  }
  // Neighbouring rows do not read the same.
  expect(titles(rows[0])).not.toEqual(titles(rows[1]));
  // The words are a texture drawn by the style sheet, not text in the page.
  expect(wall().textContent).toBe("");
  expect(css).toContain(
    ".wall-strip span::before {\n  content: attr(data-title);\n}",
  );
  // The loop moves a row by exactly one of its two copies.
  expect(css).toContain(
    "@keyframes wall-drift {\n  to {\n    translate: -50% 0;",
  );
});

it("stands still while the hero is out of view", () => {
  const element = wall();
  view.show(element, false);
  expect(element.dataset.paused).toBe("true");
  view.show(element);
  expect(element.dataset.paused).toBe("false");
  expect(css).toContain(
    '.wall[data-paused="true"] * {\n  animation-play-state: paused;\n}',
  );
});

it("does not move for people who ask for less motion, and keeps a few roles lit", () => {
  const start = css.indexOf("@media (prefers-reduced-motion: reduce) {");
  expect(start).toBeGreaterThan(-1);
  const reduced = css.slice(start);
  expect(reduced).toContain(
    ".wall-row,\n  .wall-strip [data-lit] {\n    animation: none;",
  );
  expect(reduced).toContain("color: var(--color-wall-lit);");
});

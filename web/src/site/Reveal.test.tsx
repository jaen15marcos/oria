import { render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { stubIntersections } from "../observers.test-support";
import { Reveal } from "./Reveal";
import css from "./Reveal.css?raw";

let view: ReturnType<typeof stubIntersections>;
beforeEach(() => {
  view = stubIntersections();
});
afterEach(() => vi.unstubAllGlobals());

it("shows what is inside once it comes into view, and then stops watching", () => {
  render(
    <Reveal>
      <p>Every posting gets read.</p>
    </Reveal>,
  );
  const wrapper = screen.getByText("Every posting gets read.")
    .parentElement as HTMLElement;
  expect(wrapper.dataset.shown).toBe("false");
  // Out of view: still waiting.
  view.show(wrapper, false);
  expect(wrapper.dataset.shown).toBe("false");
  view.show(wrapper);
  expect(wrapper.dataset.shown).toBe("true");
  // Shown once: scrolling away and back does not play it again.
  expect(view.watching(wrapper)).toBe(0);
});

it("hands its place among its neighbours to the style sheet, which staggers them", () => {
  render(
    <Reveal order={2}>
      <p>Second</p>
    </Reveal>,
  );
  const wrapper = screen.getByText("Second").parentElement as HTMLElement;
  expect(wrapper.style.getPropertyValue("--order")).toBe("2");
  expect(css).toContain(
    "transition-delay: calc(var(--order) * var(--duration-quick));",
  );
});

it("is simply there for people who ask for less motion, and without a script", () => {
  for (const query of [
    "(prefers-reduced-motion: reduce)",
    "(scripting: none)",
  ]) {
    const start = css.indexOf(`@media ${query} {`);
    expect(start).toBeGreaterThan(-1);
    const rule = css.slice(start, css.indexOf("\n}\n", start));
    expect(rule).toContain("opacity: 1;");
    expect(rule).toContain("translate: none;");
  }
});

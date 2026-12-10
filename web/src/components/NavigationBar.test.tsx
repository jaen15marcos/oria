import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { NavigationBar } from "./NavigationBar";

type Callback = (entries: { isIntersecting: boolean }[]) => void;
let observers: {
  callback: Callback;
  observed: Element[];
  disconnected: boolean;
}[] = [];

beforeEach(() => {
  observers = [];
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      private readonly record;
      constructor(callback: Callback) {
        this.record = {
          callback,
          observed: [] as Element[],
          disconnected: false,
        };
        observers.push(this.record);
      }
      observe(element: Element) {
        this.record.observed.push(element);
      }
      disconnect() {
        this.record.disconnected = true;
      }
    },
  );
});
afterEach(() => vi.unstubAllGlobals());

it("shows the title as the page's h1 and repeats it in the bar, hidden from assistive technology", () => {
  render(<NavigationBar title="Matches" />);
  const headings = screen.getAllByRole("heading");
  expect(headings).toHaveLength(1);
  expect(headings[0]?.tagName).toBe("H1");
  expect(headings[0]?.textContent).toBe("Matches");
  const compact = screen
    .getByRole("banner")
    .querySelector("[aria-hidden='true']");
  expect(compact?.textContent).toBe("Matches");
});

it("collapses when the large title leaves the viewport and expands when it returns", () => {
  const { unmount } = render(<NavigationBar title="Matches" />);
  const bar = screen.getByRole("banner");
  expect(bar.dataset.collapsed).toBe("false");
  expect(observers).toHaveLength(1);
  expect(observers[0]?.observed).toEqual([screen.getByRole("heading")]);

  act(() => observers[0]?.callback([{ isIntersecting: false }]));
  expect(bar.dataset.collapsed).toBe("true");
  act(() => observers[0]?.callback([{ isIntersecting: true }]));
  expect(bar.dataset.collapsed).toBe("false");

  unmount();
  expect(observers[0]?.disconnected).toBe(true);
});

it("has room for the way back on the leading side", () => {
  render(<NavigationBar title="Settings" leading={<a href="/">Matches</a>} />);
  const bar = screen.getByRole("banner");
  expect(bar.contains(screen.getByRole("link", { name: "Matches" }))).toBe(
    true,
  );
  // Before the title, so it is reached first.
  expect(bar.firstElementChild?.textContent).toBe("Matches");
});

it("has room for one trailing action", () => {
  render(
    <NavigationBar
      title="Matches"
      action={<button type="button">Edit</button>}
    />,
  );
  expect(
    screen
      .getByRole("banner")
      .contains(screen.getByRole("button", { name: "Edit" })),
  ).toBe(true);
});

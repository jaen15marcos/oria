import { act } from "@testing-library/react";
import { vi } from "vitest";

type Callback = (entries: IntersectionObserverEntry[]) => void;
type Watch = { callback: Callback; observed: Element[]; live: boolean };

/**
 * Stands in for IntersectionObserver (jsdom has none): a test says when an element comes
 * into view or leaves it. Call it in `beforeEach`; `vi.unstubAllGlobals()` puts things back.
 */
export function stubIntersections() {
  const watches: Watch[] = [];
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      private readonly watch: Watch;
      constructor(callback: Callback) {
        this.watch = { callback, observed: [], live: true };
        watches.push(this.watch);
      }
      observe(element: Element) {
        this.watch.observed.push(element);
      }
      unobserve() {}
      disconnect() {
        this.watch.live = false;
      }
    },
  );
  return {
    /** Tells every live observer of `target` whether it is in view now. */
    show(target: Element, isIntersecting = true) {
      for (const watch of watches) {
        if (!watch.live || !watch.observed.includes(target)) continue;
        act(() =>
          watch.callback([
            { target, isIntersecting } as IntersectionObserverEntry,
          ]),
        );
      }
    },
    /** How many observers still watch `target`. */
    watching: (target: Element) =>
      watches.filter((watch) => watch.live && watch.observed.includes(target))
        .length,
  };
}

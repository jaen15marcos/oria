import { cleanup } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterEach } from "vitest";

// Animations finish at once in tests, so a test never waits on a spring.
MotionGlobalConfig.skipAnimations = true;

// jsdom has no IntersectionObserver; the navigation bar watches its large title with one.
// Nothing ever intersects here; a test that cares stubs its own.
globalThis.IntersectionObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof IntersectionObserver;

afterEach(cleanup);

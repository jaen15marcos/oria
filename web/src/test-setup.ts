import { cleanup } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterEach } from "vitest";

// Animations finish at once in tests, so a test never waits on a spring.
MotionGlobalConfig.skipAnimations = true;

afterEach(cleanup);

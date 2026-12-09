import { useReducedMotion, type Transition } from "motion/react";

/*
 * Spring presets (spec 10.2: springs, 200 to 350 ms, interruptible). The motion library takes
 * these as numbers in code. <MotionConfig reducedMotion="user"> at the root drops movement
 * (transforms and layout) for people who ask for less motion; useSpring covers the properties
 * it does not, by showing the end state at once.
 */
export const spring: Transition = { type: "spring", duration: 0.3, bounce: 0 };
export const pulse: Transition = {
  type: "spring",
  duration: 0.35,
  bounce: 0.4,
};
const instant: Transition = { duration: 0 };

export function useSpring(): Transition {
  return useReducedMotion() ? instant : spring;
}

import { afterEach, expect, it } from "vitest";
import { keepReturn, takeReturn } from "./returnTo";

afterEach(() => sessionStorage.clear());

it("keeps only an invitation, and gives it once", () => {
  for (const path of [
    "/settings",
    "//evil.example",
    "/employer/join/../x",
    "/employer/join/",
  ]) {
    keepReturn(path);
    expect(takeReturn()).toBeUndefined();
  }
  keepReturn("/employer/join/abc123");
  expect(takeReturn()).toBe("/employer/join/abc123");
  expect(takeReturn()).toBeUndefined();
  // Something else written there is not followed.
  sessionStorage.setItem("oria.after-sign-in", "https://evil.example");
  expect(takeReturn()).toBeUndefined();
});

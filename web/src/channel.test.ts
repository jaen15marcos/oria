import { afterEach, expect, it } from "vitest";
import { channel, rememberChannel } from "./channel";

afterEach(() => sessionStorage.clear());

it("keeps the first clean tag of a visit, from ref or utm_source", () => {
  expect(channel()).toBeNull();
  rememberChannel("?utm_source=Newsletter-Dec&utm_medium=email");
  expect(channel()).toBe("newsletter-dec");
  rememberChannel("?ref=friend");
  expect(channel()).toBe("newsletter-dec");
});

it("keeps nothing that is not a short tag", () => {
  for (const search of [
    "",
    "?ref=",
    "?ref=<script>",
    `?ref=${"x".repeat(41)}`,
    "?q=jobs",
  ]) {
    rememberChannel(search);
    expect(channel()).toBeNull();
  }
  rememberChannel("?ref=school_fair");
  expect(channel()).toBe("school_fair");
});

import { afterEach, expect, it, vi } from "vitest";
import { channel, countVisit, rememberChannel } from "./channel";

afterEach(() => {
  sessionStorage.clear();
  vi.unstubAllGlobals();
});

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

it("counts a visit once a tab, without the visitor's cookie", () => {
  const sent = vi.fn(async () => new Response(null, { status: 204 }));
  vi.stubGlobal("fetch", sent);
  countVisit();
  countVisit();
  expect(sent).toHaveBeenCalledTimes(1);
  expect(sent).toHaveBeenCalledWith("/api/v1/visit", {
    method: "POST",
    credentials: "omit",
  });
});

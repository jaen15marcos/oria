import { screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";

it("mounts the app into #root", async () => {
  window.history.replaceState(null, "", "/gallery");
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => new Response("{}", { status: 401 })),
  );
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("matchMedia", () => ({
    matches: false,
    addEventListener() {},
    removeEventListener() {},
  }));
  document.body.innerHTML = '<div id="root"></div>';
  await import("./main");
  await waitFor(() =>
    expect(
      screen.getByRole("heading", { level: 1, name: "Components" }),
    ).toBeTruthy(),
  );
  expect(
    document.getElementById("root")?.contains(screen.getByRole("main")),
  ).toBe(true);
});

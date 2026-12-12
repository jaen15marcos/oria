import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { StopEmails } from "./StopEmails";

type Reply = { status: number; body: unknown };

function server(replies: Record<string, () => Reply>) {
  const calls: string[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init: RequestInit = {}) => {
      const key = `${init.method ?? "GET"} ${path}`;
      calls.push(key);
      const reply = replies[key]?.() ?? {
        status: 404,
        body: { error: { code: "not_found", message: "Not found." } },
      };
      return new Response(JSON.stringify(reply.body), {
        status: reply.status,
        headers: { "content-type": "application/json" },
      });
    }),
  );
  return calls;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

const PATH = "/api/v1/emails/stop/t1";

it("asks before stopping, so opening the link stops nothing", async () => {
  const calls = server({
    [`GET ${PATH}`]: () => ({ status: 200, body: { on: true } }),
    [`POST ${PATH}`]: () => ({ status: 200, body: { on: false } }),
  });
  render(<StopEmails token="t1" />);
  const button = await screen.findByRole("button", { name: "Stop the emails" });
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe(
    "Stop emails from oria?",
  );
  expect(calls).toEqual([`GET ${PATH}`]);
  fireEvent.click(button);
  await screen.findByRole("heading", { name: "No more emails" });
  expect(calls).toEqual([`GET ${PATH}`, `POST ${PATH}`]);
  expect(
    screen
      .getByRole("link", { name: "Open your settings" })
      .getAttribute("href"),
  ).toBe("/settings");
});

it("says when emails are already off, and when a link does not work", async () => {
  server({ [`GET ${PATH}`]: () => ({ status: 200, body: { on: false } }) });
  const first = render(<StopEmails token="t1" />);
  await screen.findByRole("heading", { name: "No more emails" });
  expect(screen.queryByRole("button", { name: "Stop the emails" })).toBeNull();
  first.unmount();

  server({});
  render(<StopEmails token="t1" />);
  await screen.findByRole("heading", { name: "This link does not work" });
});

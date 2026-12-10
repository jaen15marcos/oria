import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Home } from "./Home";

const ada = { id: "1", email: "ada@example.ca", role: "candidate" };

const match = {
  id: "j1",
  title: "Data Scientist",
  employer: "Wealthsimple",
  location: "Toronto, ON",
  remote: false,
  url: "https://jobs.example/j1",
  pay_min: 130000,
  pay_max: 150000,
  posted_on: "2026-12-09",
  reason: "Your churn models fit their retention work.",
};

function server(
  replies: Record<string, () => { status: number; body?: unknown }>,
) {
  const calls: { key: string; body: unknown }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init: RequestInit) => {
      const key = `${init.method} ${path}`;
      calls.push({
        key,
        body: init.body ? JSON.parse(init.body as string) : undefined,
      });
      const reply = replies[key]?.() ?? {
        status: 404,
        body: { error: { code: "not_found", message: "No." } },
      };
      return new Response(
        reply.status === 204 ? null : JSON.stringify(reply.body),
        { status: reply.status },
      );
    }),
  );
  return calls;
}

afterEach(() => vi.unstubAllGlobals());

it("lists the matches with where, pay and the reason, and links the posting", async () => {
  server({
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: {
        ran_at: null,
        matches: [
          match,
          { ...match, id: "j2", remote: true, pay_min: null, pay_max: 120000 },
          { ...match, id: "j3", pay_max: null, pay_min: null },
        ],
      },
    }),
  });
  render(<Home user={ada} reminders onSignedOut={vi.fn()} />);
  const list = await screen.findByRole("list", { name: "Roles that fit you" });
  const cards = [...list.querySelectorAll("li")].map(
    (card) => card as HTMLElement,
  );
  expect(cards).toHaveLength(3);
  expect(cards[0]?.textContent).toContain(
    "Wealthsimple · Toronto, ON · $130,000 to $150,000",
  );
  expect(cards[0]?.textContent).toContain(
    "Your churn models fit their retention work.",
  );
  expect(cards[1]?.textContent).toContain("Remote in Canada · up to $120,000");
  expect(cards[2]?.querySelector(".match-where")?.textContent).toBe(
    "Wealthsimple · Toronto, ON",
  );
  const [link] = screen.getAllByRole("link", { name: "View the posting" });
  expect(link?.getAttribute("href")).toBe("https://jobs.example/j1");
  expect(link?.getAttribute("rel")).toBe("noopener noreferrer");
});

it("says when nothing fits yet and looks again on request", async () => {
  let found: unknown[] = [];
  const calls = server({
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: { ran_at: null, matches: found },
    }),
  });
  render(<Home user={ada} reminders onSignedOut={vi.fn()} />);
  await screen.findByRole("heading", { name: "No roles fit yet" });
  found = [match];
  fireEvent.click(screen.getByRole("button", { name: "Look again" }));
  await screen.findByRole("list", { name: "Roles that fit you" });
  expect(
    calls.filter((call) => call.key === "POST /api/v1/matches/refresh"),
  ).toHaveLength(2);
});

it("turns the reminders off, and back when the server refuses", async () => {
  let status = 204;
  const calls = server({
    "POST /api/v1/matches/refresh": () => ({
      status: 503,
      body: { error: { code: "unavailable", message: "Busy." } },
    }),
    "PUT /api/v1/me/email": () =>
      status === 204
        ? { status }
        : {
            status,
            body: { error: { code: "internal", message: "Not saved." } },
          },
  });
  render(<Home user={ada} reminders onSignedOut={vi.fn()} />);
  expect((await screen.findByRole("alert")).textContent).toBe("Busy.");
  const box = screen.getByLabelText(
    "Email me if I am away (after 3 days and after 7)",
  ) as HTMLInputElement;
  expect(box.checked).toBe(true);
  fireEvent.click(box);
  await waitFor(() =>
    expect(calls.at(-1)).toEqual({
      key: "PUT /api/v1/me/email",
      body: { reminders: false },
    }),
  );
  expect(box.checked).toBe(false);
  status = 500;
  fireEvent.click(box);
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toBe("Not saved."),
  );
  expect(box.checked).toBe(false);
});

it("offers everything held about the person as a download", async () => {
  server({
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: { ran_at: null, matches: [] },
    }),
  });
  render(<Home user={ada} reminders onSignedOut={vi.fn()} />);
  const link = await screen.findByRole("link", { name: "Download my data" });
  expect(link.getAttribute("href")).toBe("/api/v1/me/export");
  expect(link.hasAttribute("download")).toBe(true);
});

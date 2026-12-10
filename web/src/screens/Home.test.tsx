import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Home } from "./Home";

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
  render(<Home />);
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
  render(<Home />);
  await screen.findByRole("heading", { name: "No roles fit yet" });
  found = [match];
  fireEvent.click(screen.getByRole("button", { name: "Look again" }));
  await screen.findByRole("list", { name: "Roles that fit you" });
  expect(
    calls.filter((call) => call.key === "POST /api/v1/matches/refresh"),
  ).toHaveLength(2);
});

it("shows the matches and nothing else: the account is behind one link", async () => {
  server({
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: { ran_at: null, matches: [match] },
    }),
  });
  render(<Home />);
  // While looking: a placeholder in the shape of the list, never a bare spinner.
  expect(
    screen.getByRole("status", { name: "Looking for roles that fit" }),
  ).toBeTruthy();
  await screen.findByRole("list", { name: "Roles that fit you" });
  expect(screen.queryByRole("status")).toBeNull();
  expect(
    screen.getByRole("link", { name: "Settings" }).getAttribute("href"),
  ).toBe("/settings");
  expect(screen.queryByRole("button", { name: /sign out|delete/i })).toBeNull();
  expect(screen.queryByRole("checkbox")).toBeNull();
});

it("says what went wrong when looking fails, and offers to look again", async () => {
  let fail = true;
  server({
    "POST /api/v1/matches/refresh": () =>
      fail
        ? {
            status: 503,
            body: { error: { code: "unavailable", message: "Busy." } },
          }
        : { status: 200, body: { ran_at: null, matches: [match] } },
  });
  render(<Home />);
  expect((await screen.findByRole("alert")).textContent).toBe("Busy.");
  fail = false;
  fireEvent.click(screen.getByRole("button", { name: "Look again" }));
  await screen.findByRole("list", { name: "Roles that fit you" });
  expect(screen.queryByRole("alert")).toBeNull();
});

import {
  fireEvent,
  render as renderBare,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { ToastProvider } from "../components/Toast";
import { Home } from "./Home";
import { possessive } from "./MatchList";
import css from "./Matches.css?raw";

// The home screen says what it did in a toast, as the app gives it one.
const render = (screen: ReactElement) =>
  renderBare(<ToastProvider>{screen}</ToastProvider>);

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
  saved: false,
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
  // The loading state has gone, and nothing has been announced.
  expect(document.querySelector(".skeleton")).toBeNull();
  expect(screen.getByRole("status").textContent).toBe("");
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

it("keeps a role, and turns one down for good unless it is undone at once", async () => {
  const other = { ...match, id: "j2", title: "Machine Learning Engineer" };
  let list = [match, other];
  const calls = server({
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: { ran_at: null, matches: list },
    }),
    "PUT /api/v1/matches/j1/mark": () => ({
      status: 200,
      body: { ran_at: null, matches: list },
    }),
    "PUT /api/v1/matches/j2/mark": () => ({
      status: 200,
      body: { ran_at: null, matches: list },
    }),
  });
  render(<Home />);
  // Each button names its role: there is one of each per match.
  const save = await screen.findByRole("button", {
    name: "Save: Data Scientist",
  });
  expect(save.getAttribute("aria-pressed")).toBe("false");
  expect(save.textContent).toBe("Save");

  list = [{ ...match, saved: true }, other];
  fireEvent.click(save);
  const saved = await screen.findByRole("button", {
    name: "Saved: Data Scientist",
  });
  expect(saved.getAttribute("aria-pressed")).toBe("true");
  expect(calls.at(-1)).toEqual({
    key: "PUT /api/v1/matches/j1/mark",
    body: { mark: "saved" },
  });
  // Pressing it again takes the save back.
  list = [match, other];
  fireEvent.click(saved);
  await screen.findByRole("button", { name: "Save: Data Scientist" });
  expect(calls.at(-1)?.body).toEqual({ mark: "none" });

  // Not for me: the role leaves the list, and a toast offers the way back.
  list = [match];
  fireEvent.click(
    screen.getByRole("button", {
      name: "Not for me: Machine Learning Engineer",
    }),
  );
  await waitFor(() =>
    expect(screen.queryByText("Machine Learning Engineer")).toBeNull(),
  );
  expect(calls.at(-1)).toEqual({
    key: "PUT /api/v1/matches/j2/mark",
    body: { mark: "dismissed" },
  });
  const toast = await screen.findByRole("status");
  expect(toast.textContent).toContain("Removed. It won't be shown again.");
  list = [match, other];
  fireEvent.click(within(toast).getByRole("button", { name: "Undo" }));
  await screen.findByText("Machine Learning Engineer");
  expect(calls.at(-1)).toEqual({
    key: "PUT /api/v1/matches/j2/mark",
    body: { mark: "none" },
  });
});

it("says so when a mark could not be saved, and leaves the list as it was", async () => {
  server({
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: { ran_at: null, matches: [match] },
    }),
    "PUT /api/v1/matches/j1/mark": () => ({
      status: 500,
      body: { error: { code: "internal", message: "Not now." } },
    }),
  });
  render(<Home />);
  fireEvent.click(
    await screen.findByRole("button", { name: "Not for me: Data Scientist" }),
  );
  expect((await screen.findByRole("alert")).textContent).toBe("Not now.");
  expect(screen.getByText("Data Scientist")).toBeTruthy();
  // Nothing was removed, so nothing says it was.
  expect(screen.getByRole("status").textContent).toBe("");
});

it("holds the screen's column to the screen's width, whatever is inside it", () => {
  expect(css).toMatch(
    /\.home-column \{[^}]*grid-template-columns: minmax\(0, 1fr\);/,
  );
});

it("sets what can be done with a role on one row, the kept one with a tick", () => {
  expect(css).toMatch(
    /\.match-actions \{\n  display: flex;\n  flex-wrap: wrap;/,
  );
  expect(css).toContain('.match-actions [aria-pressed="true"]::before {');
});

it("lets a person say they applied, when applications are switched on", async () => {
  window.history.replaceState(null, "", "/");
  const calls = server({
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: {
        ran_at: null,
        matches: [
          { ...match, origin: "careers" },
          {
            ...match,
            id: "j2",
            title: "Data Analyst",
            origin: "employer",
            applied: true,
          },
        ],
      },
    }),
    "PUT /api/v1/applications/j1": () => ({
      status: 200,
      body: { applications: [] },
    }),
  });
  render(<Home features={["applications"]} />);
  // Where each posting came from is said in words.
  await screen.findByText("From Wealthsimple's own careers site");
  expect(screen.getByText("Posted on oria by Wealthsimple")).toBeTruthy();
  // One already applied for leads to the applications; the other can be marked.
  expect(
    screen
      .getByRole("link", {
        name: "Applied: Data Analyst. See your applications",
      })
      .getAttribute("href"),
  ).toBe("/applications");
  fireEvent.click(
    screen.getByRole("button", { name: "I applied: Data Scientist" }),
  );
  await screen.findByRole("link", {
    name: "Applied: Data Scientist. See your applications",
  });
  expect(calls.at(-1)).toEqual({
    key: "PUT /api/v1/applications/j1",
    body: { stage: "sent" },
  });
  const status = screen.getByRole("status");
  expect(status.textContent).toContain("Kept in your applications as applied.");
  fireEvent.click(within(status).getByRole("button", { name: "See them" }));
  await waitFor(() => expect(window.location.pathname).toBe("/applications"));
  window.history.replaceState(null, "", "/");
});

it('does not offer "I applied" when applications are off, and says when it fails', async () => {
  server({
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: { ran_at: null, matches: [match] },
    }),
  });
  const { unmount } = render(<Home />);
  await screen.findByRole("list", { name: "Roles that fit you" });
  expect(screen.queryByRole("button", { name: /I applied/ })).toBeNull();
  expect(screen.queryByRole("link", { name: "Applications" })).toBeNull();
  unmount();

  render(<Home features={["applications"]} />);
  fireEvent.click(
    await screen.findByRole("button", { name: "I applied: Data Scientist" }),
  );
  expect((await screen.findByRole("alert")).textContent).toBe("No.");
  expect(
    screen.getByRole("button", { name: "I applied: Data Scientist" }),
  ).toBeTruthy();
});

it("offers a CV for each role only while tailored CVs are switched on", async () => {
  const replies = {
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: { ran_at: null, matches: [match] },
    }),
  };
  server(replies);
  const { unmount } = render(<Home features={["tailoring"]} />);
  const link = await screen.findByRole("link", {
    name: "A CV for this role: Data Scientist",
  });
  expect(link.getAttribute("href")).toBe("/matches/j1/cv");
  unmount();
  server(replies);
  render(<Home features={[]} />);
  await screen.findByText("Your churn models fit their retention work.");
  expect(screen.queryByRole("link", { name: /A CV for this role/ })).toBeNull();
});

it("writes a name that ends in s with the apostrophe alone", () => {
  expect(possessive("Wealthsimple")).toBe("Wealthsimple's");
  expect(possessive("Achievers")).toBe("Achievers'");
  expect(possessive("RBC Royal Bank of Canada Branches")).toBe(
    "RBC Royal Bank of Canada Branches'",
  );
});

it("puts what waits on the person above the roles, and leaves out the roles themselves", async () => {
  server({
    "GET /api/v1/today": () => ({
      status: 200,
      body: {
        items: [
          {
            kind: "approve",
            text: "Your CV for Data Analyst at Shopify is written. Check it and approve it.",
            href: "/matches/j9/cv",
          },
          { kind: "look", text: "1 role to look at", href: "/" },
        ],
      },
    }),
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: { ran_at: null, matches: [match] },
    }),
  });
  render(<Home features={["tailoring"]} />);
  const waiting = await screen.findByRole("region", { name: "What needs you" });
  const link = within(waiting).getByRole("link", {
    name: "Your CV for Data Analyst at Shopify is written. Check it and approve it.",
  });
  expect(link.getAttribute("href")).toBe("/matches/j9/cv");
  expect(within(waiting).queryByText("1 role to look at")).toBeNull();
});

it("shows the roles without it when what waits cannot be had", async () => {
  server({
    "POST /api/v1/matches/refresh": () => ({
      status: 200,
      body: { ran_at: null, matches: [match] },
    }),
  });
  render(<Home />);
  await screen.findByText("Your churn models fit their retention work.");
  expect(screen.queryByRole("region", { name: "What needs you" })).toBeNull();
});

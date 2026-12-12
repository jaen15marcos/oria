import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Applications } from "./Applications";
import css from "./Applications.css?raw";

const one = {
  id: "j1",
  title: "Data Scientist",
  employer: "Wealthsimple",
  stage: "sent",
  posting_open: true,
  history: [{ stage: "sent", at: "2026-12-11T15:00:00Z" }],
  sent_cv: null,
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
        status: 500,
        body: {
          error: {
            code: "internal",
            message: "Something went wrong on our side.",
          },
        },
      };
      return new Response(JSON.stringify(reply.body), { status: reply.status });
    }),
  );
  return calls;
}

afterEach(() => {
  vi.unstubAllGlobals();
  window.history.replaceState(null, "", "/");
});

it("shows each application with its stage and dates, and how many stand at each stage", async () => {
  server({
    "GET /api/v1/applications": () => ({
      status: 200,
      body: {
        applications: [
          one,
          {
            ...one,
            id: "j2",
            title: "Data Analyst",
            employer: "Shopify",
            stage: "interview",
            posting_open: false,
            history: [
              { stage: "sent", at: "2026-12-01T15:00:00Z" },
              { stage: "interview", at: "2026-12-09T15:00:00Z" },
            ],
            sent_cv: {
              sections: [
                {
                  heading: "Experience",
                  claims: [{ text: "Built revenue dashboards in SQL" }],
                },
              ],
            },
          },
        ],
      },
    }),
  });
  render(<Applications features={["applications"]} />);
  const list = await screen.findByRole("list", { name: "Your applications" });
  // One row an application: the lines of a CV sent are lists of their own inside a row.
  const rows = within(list)
    .getAllByRole("listitem")
    .filter((row) => row.parentElement === list);
  expect(rows).toHaveLength(2);
  expect(rows[0]?.textContent).toContain("Data ScientistWealthsimple");
  expect(rows[0]?.textContent).toContain("Applied Dec 11");
  // A posting that has closed is said to be; the application is still the person's.
  expect(rows[1]?.textContent).toContain("Shopify · The posting has closed");
  expect(rows[1]?.textContent).toContain("Applied Dec 1 · Interview Dec 9");
  // The exact CV sent, when oria prepared it; none for the one sent another way.
  expect(
    within(rows[1] as HTMLElement).getByText("The CV you sent"),
  ).toBeTruthy();
  expect(rows[1]?.textContent).toContain("Built revenue dashboards in SQL");
  expect(
    within(rows[0] as HTMLElement).queryByText("The CV you sent"),
  ).toBeNull();
  expect(
    (screen.getByLabelText("Stage: Data Analyst") as HTMLSelectElement).value,
  ).toBe("interview");
  // The person's own rate, from the dates: both were sent, one led to an interview (and so
  // was replied to); too few for a share.
  expect(
    screen.getByRole("region", { name: "How your applications went" })
      .textContent,
  ).toBe("1 of 2applications you sent led to an interview. 1 had a reply.");
  // The counts name all six stages, in order.
  const counts = screen.getByLabelText("Applications by stage");
  expect(
    [...counts.querySelectorAll("div")].map((cell) => cell.textContent),
  ).toEqual([
    "Prepared0",
    "Applied1",
    "They replied0",
    "Interview1",
    "Offer0",
    "Closed0",
  ]);
  expect(
    screen
      .getByRole("link", { name: "Applications" })
      .getAttribute("aria-current"),
  ).toBe("page");
});

it("moves an application to another stage and shows the list as the server has it", async () => {
  const calls = server({
    "GET /api/v1/applications": () => ({
      status: 200,
      body: { applications: [one] },
    }),
    "PUT /api/v1/applications/j1": () => ({
      status: 200,
      body: {
        applications: [
          {
            ...one,
            stage: "offer",
            history: [
              ...one.history,
              { stage: "offer", at: "2026-12-20T15:00:00Z" },
            ],
          },
        ],
      },
    }),
  });
  render(<Applications features={["applications"]} />);
  fireEvent.change(await screen.findByLabelText("Stage: Data Scientist"), {
    target: { value: "offer" },
  });
  await screen.findByText("Applied Dec 11 · Offer Dec 20");
  expect(calls.at(-1)).toEqual({
    key: "PUT /api/v1/applications/j1",
    body: { stage: "offer" },
  });
});

it("says so when a change is refused, and leaves the list as it was", async () => {
  server({
    "GET /api/v1/applications": () => ({
      status: 200,
      body: { applications: [one] },
    }),
    "PUT /api/v1/applications/j1": () => ({
      status: 409,
      body: {
        error: {
          code: "too_many_changes",
          message:
            "This application has changed stage too many times for more to be kept.",
        },
      },
    }),
  });
  render(<Applications features={["applications"]} />);
  fireEvent.change(await screen.findByLabelText("Stage: Data Scientist"), {
    target: { value: "closed" },
  });
  expect((await screen.findByRole("alert")).textContent).toContain(
    "too many times",
  );
  expect(
    (screen.getByLabelText("Stage: Data Scientist") as HTMLSelectElement).value,
  ).toBe("sent");
});

it("says what to do when there are none, and when they cannot be loaded", async () => {
  server({
    "GET /api/v1/applications": () => ({
      status: 200,
      body: { applications: [] },
    }),
  });
  const { unmount } = render(<Applications features={["applications"]} />);
  expect(
    await screen.findByRole("heading", { name: "No applications yet" }),
  ).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "See your matches" }));
  await waitFor(() => expect(window.location.pathname).toBe("/"));
  unmount();

  server({});
  render(<Applications features={["applications"]} />);
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Something went wrong on our side.",
  );
});

it("gives each count the room its words need, so larger text means fewer to a row", () => {
  expect(css).toContain(
    "grid-template-columns: repeat(auto-fit, minmax(var(--count-width), 1fr));",
  );
  // Figures stand under their words and rows start at the column's edge: no list indents.
  expect(css).toMatch(/\.stage-counts dd \{\s*margin: 0;/);
  expect(css).toMatch(/\.applications \{[^}]*padding: 0;\s*list-style: none;/);
  // The stage's choice wraps under its word, and never wider than the row.
  expect(css).toMatch(/\.stage-field \{[^}]*flex-wrap: wrap;/);
  expect(css).toMatch(/\.stage-field select \{[^}]*max-width: 100%;/);
});

it("says no rate before the first application is sent", async () => {
  server({
    "GET /api/v1/applications": () => ({
      status: 200,
      body: {
        applications: [
          {
            ...one,
            stage: "prepared",
            history: [{ stage: "prepared", at: "2026-12-11T15:00:00Z" }],
          },
        ],
      },
    }),
  });
  render(<Applications features={["applications"]} />);
  await screen.findByRole("list", { name: "Your applications" });
  expect(
    screen.queryByRole("region", { name: "How your applications went" }),
  ).toBeNull();
});

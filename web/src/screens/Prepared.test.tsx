import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { Prepared as Shown } from "../api";
import { POLL_MS, Prepared } from "./Prepared";
import css from "./Prepared.css?raw";

type Reply = { status: number; body?: unknown };

function server(replies: Record<string, (body: unknown) => Reply>) {
  const calls: { key: string; body: unknown }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init: RequestInit) => {
      const key = `${init.method} ${path}`;
      const body = init.body ? JSON.parse(init.body as string) : undefined;
      calls.push({ key, body });
      const reply = replies[key]?.(body) ?? {
        status: 404,
        body: { error: { code: "not_found", message: "No." } },
      };
      return new Response(JSON.stringify(reply.body), { status: reply.status });
    }),
  );
  return calls;
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const written: Shown = {
  id: "t1",
  status: "ready",
  problem: null,
  current: true,
  approved: false,
  role: { title: "Data Analyst", employer: "Wealthsimple" },
  lines: [
    {
      heading: "Experience",
      text: "Data Analyst, Shopify, 2022 to present",
      changed: false,
      from: ["Data Analyst, Shopify, 2022 to present"],
    },
    {
      heading: "Experience",
      text: "Built weekly revenue dashboards for the business in SQL and Python",
      changed: true,
      from: ["Built weekly revenue dashboards in SQL and Python"],
    },
    {
      heading: "Skills",
      text: "SQL",
      changed: false,
      from: ["SQL"],
    },
  ],
};
const as = (prepared: Shown) => ({ status: 200, body: { prepared } });
const ASK = "POST /api/v1/matches/j1/prepare";
const GET = "GET /api/v1/matches/j1/prepared";

it("asks for the CV, says it is being written, and shows it when it is", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  let ready = false;
  const waiting = { ...written, status: "queued" as const, lines: null };
  const calls = server({
    [ASK]: () => ({ status: 202, body: { prepared: waiting } }),
    [GET]: () => as(ready ? written : waiting),
  });
  render(<Prepared job="j1" features={["tailoring"]} />);
  const waitingNote = await screen.findByText(/Writing it from your CV/);
  expect(waitingNote.getAttribute("role")).toBe("status");
  expect(screen.getByText("Data Analyst at Wealthsimple")).toBeTruthy();
  ready = true;
  await act(() => vi.advanceTimersByTimeAsync(POLL_MS));
  // Each section under its heading; the reworded line marked, beside the line it rests on.
  const experience = await screen.findByRole("heading", { name: "Experience" });
  expect(experience).toBeTruthy();
  const changed = screen
    .getByText(
      "Built weekly revenue dashboards for the business in SQL and Python",
    )
    .closest("li") as HTMLElement;
  expect(within(changed).getByText("Changed")).toBeTruthy();
  expect(
    within(changed).getByText(
      "Built weekly revenue dashboards in SQL and Python",
    ),
  ).toBeTruthy();
  // The line and its source read the same; the source is hidden on a phone (CSS below).
  const same = screen.getAllByText("SQL")[0]?.closest("li") as HTMLElement;
  expect(within(same).queryByText("Changed")).toBeNull();
  expect(calls.map((call) => call.key)).toEqual([ASK, GET]);
});

it("keeps a line changed only to what the CV says, and approves the whole", async () => {
  let shown = written;
  const calls = server({
    [ASK]: () => as(shown),
    "PUT /api/v1/matches/j1/prepared/lines/1": (body) => {
      const text = (body as { text: string }).text;
      if (text.includes("Google"))
        return {
          status: 422,
          body: {
            error: {
              code: "not_in_your_cv",
              message:
                "“Google” is not in the line of your CV this comes from. Keep to what your CV says.",
            },
          },
        };
      shown = {
        ...shown,
        lines: (shown.lines ?? []).map((line, n) =>
          n === 1 ? { ...line, text } : line,
        ),
      };
      return as(shown);
    },
    "POST /api/v1/matches/j1/prepared/approve": () => {
      shown = { ...shown, approved: true };
      return as(shown);
    },
  });
  render(<Prepared job="j1" features={["tailoring"]} />);
  fireEvent.click(
    await screen.findByRole("button", {
      name: "Change this line: Built weekly revenue dashboards for the business in SQL and Python",
    }),
  );
  const field = screen.getByLabelText("This line, in your words");
  expect(document.activeElement).toBe(field);
  fireEvent.change(field, {
    target: { value: "Built revenue dashboards at Google" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect((await screen.findByRole("alert")).textContent).toMatch(/Google/);
  // Refused: the field stays open with the person's words in it.
  expect(
    (screen.getByLabelText("This line, in your words") as HTMLTextAreaElement)
      .value,
  ).toBe("Built revenue dashboards at Google");
  fireEvent.change(field, {
    target: { value: "Built the weekly revenue dashboards in SQL and Python" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(
    await screen.findByText(
      "Built the weekly revenue dashboards in SQL and Python",
    ),
  ).toBeTruthy();
  expect(screen.queryByLabelText("This line, in your words")).toBeNull();

  fireEvent.click(screen.getByRole("button", { name: "Approve this CV" }));
  expect((await screen.findByRole("status")).textContent).toBe(
    "Approved. This is the CV to send for this role.",
  );
  expect(calls.map((call) => call.key)).toEqual([
    ASK,
    "PUT /api/v1/matches/j1/prepared/lines/1",
    "PUT /api/v1/matches/j1/prepared/lines/1",
    "POST /api/v1/matches/j1/prepared/approve",
  ]);
});

it("does not offer to approve a line that rests on nothing, or a CV that is out of date", async () => {
  const unsourced: Shown = {
    ...written,
    lines: [{ heading: "Skills", text: "SQL", changed: true, from: [] }],
  };
  server({ [ASK]: () => as(unsourced) });
  const { unmount } = render(<Prepared job="j1" features={["tailoring"]} />);
  expect(await screen.findByText("Not tied to a line of your CV")).toBeTruthy();
  expect(
    (
      screen.getByRole("button", {
        name: "Approve this CV",
      }) as HTMLButtonElement
    ).disabled,
  ).toBe(true);
  unmount();

  server({ [ASK]: () => as({ ...written, current: false }) });
  render(<Prepared job="j1" features={["tailoring"]} />);
  const outOfDate = await screen.findByText(/changed since this was written/);
  expect(outOfDate.getAttribute("role")).toBe("status");
  expect(
    (
      screen.getByRole("button", {
        name: "Approve this CV",
      }) as HTMLButtonElement
    ).disabled,
  ).toBe(true);
  expect(screen.queryByRole("button", { name: /Change this line/ })).toBeNull();
});

it("says why none was written and asks again on request", async () => {
  let failed = true;
  const calls = server({
    [ASK]: () =>
      as(
        failed
          ? {
              ...written,
              status: "failed",
              lines: null,
              problem: "This role has closed, so no CV was written for it.",
            }
          : written,
      ),
  });
  render(<Prepared job="j1" features={["tailoring"]} />);
  expect((await screen.findByRole("alert")).textContent).toBe(
    "This role has closed, so no CV was written for it.",
  );
  failed = false;
  fireEvent.click(screen.getByRole("button", { name: "Ask again" }));
  await screen.findByRole("heading", { name: "Experience" });
  expect(calls.map((call) => call.key)).toEqual([ASK, ASK]);
});

it("says so when the server cannot be reached", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => {
      throw new TypeError("offline");
    }),
  );
  render(<Prepared job="j1" features={["tailoring"]} />);
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toMatch(/Can't reach oria/),
  );
});

it("puts the CV's own line beside the role's from 768 wide, and only where they differ on a phone", () => {
  expect(css).toMatch(
    /\.prepared-line:not\(\.prepared-changed\) \.prepared-original \{\s*display: none;/,
  );
  expect(css).toMatch(
    /@media \(min-width: 768px\) \{\s*\.prepared-line \{\s*grid-template-columns: minmax\(0, 3fr\) minmax\(0, 2fr\);/,
  );
});

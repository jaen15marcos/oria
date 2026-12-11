import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ProfileState } from "../api";
import { ToastProvider } from "../components/Toast";
import { EditAnswer } from "./Answers";

const state: ProfileState = {
  next_step: 11,
  profile: {
    search_stage: "now",
    work_status: "citizen_pr",
    requires_fee_waiver: false,
    roles: ["data-scientist"],
    waitlist: null,
    family: "tech",
    experience: "mid",
    location_mode: "remote",
    city: null,
    employer_kind: "startup",
    companies: [],
    pay_floor: 100000,
    agent_mode: "copilot",
    weekly_applications: 15,
    cv_later: false,
    complete: true,
    reminders: true,
  },
};

function server(reply: () => { status: number; body: unknown }) {
  const calls: { key: string; body: unknown }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init: RequestInit) => {
      calls.push({
        key: `${init.method} ${path}`,
        body: init.body ? JSON.parse(init.body as string) : undefined,
      });
      const { status, body } = reply();
      return new Response(JSON.stringify(body), { status });
    }),
  );
  return calls;
}

const show = (step: number, onSaved = vi.fn()) => {
  render(
    <ToastProvider>
      <EditAnswer step={step} state={state} onSaved={onSaved} />
    </ToastProvider>,
  );
  return onSaved;
};

beforeEach(() => window.history.replaceState(null, "", "/settings/answers/4"));
afterEach(() => vi.unstubAllGlobals());

it("shows the question as a form of its own: the answer chosen, no progress, and Save", () => {
  show(4);
  expect(
    screen.getByRole("heading", { level: 1, name: "How much experience?" }),
  ).toBeTruthy();
  expect(document.title).toBe("How much experience?");
  // Not a step of a flow: no count and no progress bar.
  expect(screen.queryByText(/Step \d+ of 10/)).toBeNull();
  expect(screen.queryByRole("progressbar")).toBeNull();
  expect(
    (screen.getByLabelText("2 to 7 years") as HTMLInputElement).checked,
  ).toBe(true);
  expect(screen.getByRole("button", { name: "Save" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
  // The way back changes nothing.
  expect(
    screen.getByRole("link", { name: "Settings" }).getAttribute("href"),
  ).toBe("/settings");
});

it("leaves the words about the flow out of a question asked again", () => {
  show(1);
  expect(screen.getByText("This sets how often we look.")).toBeTruthy();
  expect(screen.queryByText(/Ten quick questions/)).toBeNull();
});

it("saves the new answer, says so, and goes back to the settings", async () => {
  const next = {
    ...state,
    profile: { ...state.profile, experience: "senior" },
  };
  const calls = server(() => ({ status: 200, body: next }));
  const onSaved = show(4);
  fireEvent.click(screen.getByLabelText("8 or more, or leading people"));
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(window.location.pathname).toBe("/settings"));
  expect(calls).toEqual([
    { key: "PUT /api/v1/profile/answers/4", body: { value: "senior" } },
  ]);
  expect(onSaved).toHaveBeenCalledWith(next);
  expect(screen.getByRole("status").textContent).toContain(
    "Saved. Your matches follow on your next visit.",
  );
});

it("asks for the kind of employer next when new roles cleared it", async () => {
  // Roles of another kind have other kinds of employer: the server clears that answer.
  server(() => ({
    status: 200,
    body: {
      next_step: 6,
      profile: { ...state.profile, family: "finance", employer_kind: null },
    },
  }));
  show(4);
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(window.location.pathname).toBe("/settings/answers/6"),
  );
  // Why the person is on another question is said.
  expect(screen.getByRole("status").textContent).toContain(
    "Saved. Now the kind of employer: it goes with the roles.",
  );
});

it("says why an answer could not be saved, and stays on the question", async () => {
  server(() => ({
    status: 409,
    body: {
      error: {
        code: "answer_earlier_first",
        message: "Answer the earlier questions first.",
      },
    },
  }));
  const onSaved = show(4);
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Answer the earlier questions first.",
  );
  expect(window.location.pathname).toBe("/settings/answers/4");
  expect(onSaved).not.toHaveBeenCalled();
});

it("takes a new CV from the settings, follows its reading, and comes back", async () => {
  window.history.replaceState(null, "", "/settings/answers/10");
  const cv = (status: string, problem: string | null = null) => ({
    status: 200,
    body: {
      document: { id: "d1", filename: null, status, problem },
      strength: null,
    },
  });
  let reply = cv("received");
  const calls = server(() => reply);
  show(10);
  expect(
    screen.getByRole("heading", { level: 1, name: "Add a new CV" }),
  ).toBeTruthy();
  expect(screen.getByText(/takes the place of the one you gave/)).toBeTruthy();
  // Nothing to put off here, and no step of a flow.
  expect(screen.queryByRole("button", { name: "Add it later" })).toBeNull();
  expect(screen.queryByRole("progressbar")).toBeNull();

  fireEvent.click(
    screen.getByRole("button", { name: "Paste the text instead" }),
  );
  fireEvent.change(screen.getByLabelText("Your CV as text"), {
    target: { value: "Ada Lovelace. Data scientist at Shopify since 2020." },
  });
  reply = cv("done");
  fireEvent.click(screen.getByRole("button", { name: "Use this text" }));
  await waitFor(() => expect(window.location.pathname).toBe("/settings"));
  expect(calls[0]?.key).toBe("POST /api/v1/profile/cv/text");
  expect(screen.getByRole("status").textContent).toContain(
    "Your new CV has been read.",
  );
});

it("says why a new CV could not be read, and offers the form again", async () => {
  window.history.replaceState(null, "", "/settings/answers/10");
  server(() => ({
    status: 200,
    body: {
      document: {
        id: "d1",
        filename: null,
        status: "failed",
        problem:
          "We couldn't read this CV. Try another file, or paste the text.",
      },
      strength: null,
    },
  }));
  show(10);
  fireEvent.click(
    screen.getByRole("button", { name: "Paste the text instead" }),
  );
  fireEvent.change(screen.getByLabelText("Your CV as text"), {
    target: { value: "Some text that is long enough to send." },
  });
  fireEvent.click(screen.getByRole("button", { name: "Use this text" }));
  expect((await screen.findByRole("alert")).textContent).toBe(
    "We couldn't read this CV. Try another file, or paste the text.",
  );
  expect(window.location.pathname).toBe("/settings/answers/10");
  expect(
    screen.getByRole("heading", { level: 1, name: "Add a new CV" }),
  ).toBeTruthy();
});

import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ProfileState } from "../api";
import { Onboarding } from "./Onboarding";

const empty: ProfileState = {
  profile: {
    search_stage: null,
    work_status: null,
    requires_fee_waiver: false,
    roles: [],
    waitlist: null,
    family: null,
    experience: null,
    location_mode: null,
    city: null,
    employer_kind: null,
    companies: [],
    pay_floor: null,
    agent_mode: null,
    weekly_applications: null,
    cv_later: false,
    complete: false,
    reminders: true,
  },
  next_step: 1,
};

type Call = { key: string; body?: Record<string, unknown> };

/** A server that accepts every answer and moves on; `fail` makes the next answer fail. */
function server(start: ProfileState = empty) {
  const calls: Call[] = [];
  const control = {
    /** How many open roles the preview answers. */
    fitting: 12,
    fail: false,
    stages: [] as string[],
    matches: [] as Record<string, unknown>[],
  };
  let state = structuredClone(start);
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init: RequestInit) => {
      const key = `${init.method} ${path}`;
      const body =
        typeof init.body === "string" ? JSON.parse(init.body) : undefined;
      calls.push({ key, body });
      const json = (status: number, value: unknown) =>
        new Response(JSON.stringify(value), { status });
      if (key === "GET /api/v1/reference/roles") {
        return json(200, {
          families: [],
          roles: [
            { id: "data-scientist", label: "Data scientist", family: "tech" },
            { id: "accountant", label: "Accountant", family: "finance" },
          ],
        });
      }
      if (key === "GET /api/v1/reference/cities") {
        return json(200, {
          cities: [
            { id: "toronto-on", label: "Toronto, ON" },
            { id: "ottawa-on", label: "Ottawa, ON" },
          ],
        });
      }
      if (key === "GET /api/v1/profile/preview")
        return json(200, { count: control.fitting });
      if (key === "POST /api/v1/matches/refresh") {
        return json(200, {
          ran_at: null,
          matches: control.matches,
        });
      }
      if (key === "GET /api/v1/profile/pay-bands") {
        return json(200, {
          bands: [100000, 125000, 150000],
          from_postings: false,
        });
      }
      if (key === "GET /api/v1/profile") return json(200, state);
      if (
        key === "PUT /api/v1/profile/cv" ||
        key === "POST /api/v1/profile/cv/text"
      ) {
        if (control.fail) {
          control.fail = false;
          return json(422, {
            error: {
              code: "unreadable_cv",
              message:
                "Upload a PDF, Word (.docx), OpenDocument (.odt), RTF or text file, or paste the text.",
            },
          });
        }
        state = {
          profile: { ...state.profile, complete: true },
          next_step: 11,
        };
        return json(202, {
          document: {
            id: "d",
            filename: null,
            status: "received",
            problem: null,
          },
        });
      }
      if (key === "GET /api/v1/profile/cv") {
        const status = control.stages.shift() ?? "done";
        return json(200, {
          document: {
            id: "d",
            filename: null,
            status,
            problem:
              status === "queued"
                ? "We'll read your CV shortly. You can carry on."
                : null,
          },
          strength:
            status === "done"
              ? { percent: 54, tips: ["Add a project", "Add your education"] }
              : null,
        });
      }
      const step = Number(path.split("/").pop());
      if (control.fail) {
        control.fail = false;
        return json(422, {
          error: {
            code: "invalid_answer",
            message: "Choose one of the options.",
          },
        });
      }
      if (body?.roles) state.profile.roles = body.roles;
      if (state.profile.roles.length > 0) state.profile.family = "tech";
      const stays = step === 3 && state.profile.roles.length === 0;
      state = {
        profile: { ...state.profile, complete: step === 10 },
        next_step:
          step === 10 ? 11 : stays ? 3 : Math.max(state.next_step, step + 1),
      };
      return json(200, state);
    }),
  );
  return { calls, control };
}

const heading = (step: number) =>
  screen.findByRole("heading", { name: new RegExp(`^Step ${step} of 10`) });
const choose = (label: string) => fireEvent.click(screen.getByLabelText(label));
const next = (name = "Continue") =>
  fireEvent.click(screen.getByRole("button", { name }));
const progress = () =>
  Number(screen.getByRole("progressbar").getAttribute("aria-valuenow"));
const answers = (calls: Call[]) =>
  calls
    .filter((call) => call.key.startsWith("PUT"))
    .map((call) => [call.key, call.body]);

function pick(label: string, text: string, option: string) {
  const input = screen.getByRole("combobox", { name: label });
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: text } });
  fireEvent.mouseDown(screen.getByRole("option", { name: option }));
}

beforeEach(() => {
  vi.stubGlobal("matchMedia", () => ({
    matches: true,
    addEventListener() {},
    removeEventListener() {},
  }));
});
afterEach(() => vi.unstubAllGlobals());

describe("Onboarding", () => {
  it("asks the ten questions in order and celebrates at the end", async () => {
    const { calls, control } = server();
    const done = vi.fn();
    render(<Onboarding initial={empty} onDone={done} />);

    await heading(1);
    expect(progress()).toBe(15);
    expect(document.title).toBe("Step 1 of 10");
    expect(screen.getByRole("button", { name: "Continue" })).toHaveProperty(
      "disabled",
      true,
    );
    expect(screen.queryByRole("button", { name: "Back" })).toBeNull();
    choose("Applying now");
    next();

    const second = await heading(2);
    expect(progress()).toBeGreaterThan(15);
    // Keyboard and screen-reader users start at the new question.
    expect(document.activeElement).toBe(second);
    choose("Work permit");
    next();

    await heading(3);
    expect(screen.getByRole("button", { name: "Continue" })).toHaveProperty(
      "disabled",
      true,
    );
    await waitFor(() => pick("Add a role", "data", "Data scientist"));
    expect(
      screen.getByRole("list", { name: "Chosen roles" }).textContent,
    ).toContain("Data scientist");
    fireEvent.click(
      screen.getByRole("button", { name: "Remove Data scientist" }),
    );
    expect(screen.queryByRole("list", { name: "Chosen roles" })).toBeNull();
    pick("Add a role", "data", "Data scientist");
    next();

    await heading(4);
    // Good news is told under the card, in a line whose room is always kept.
    const fitting = document.querySelector(".onboarding-fitting");
    expect(fitting?.textContent).toBe("12 open roles fit so far.");
    expect(fitting?.getAttribute("aria-live")).toBe("polite");
    // The row above the card is there on every step, so the card never jumps.
    expect(document.querySelector(".onboarding-bar")).toBeTruthy();
    // A count of zero mid-way only discourages: the line then says nothing.
    control.fitting = 0;
    choose("2 to 7 years");
    next();

    await heading(5);
    await waitFor(() =>
      expect(document.querySelector(".onboarding-fitting")?.textContent).toBe(
        "",
      ),
    );
    choose("Both");
    expect(screen.getByRole("button", { name: "Continue" })).toHaveProperty(
      "disabled",
      true,
    );
    await waitFor(() => pick("City", "tor", "Toronto, ON"));
    next();

    await heading(6);
    expect(screen.getByLabelText("A start-up")).toBeTruthy();
    choose("A start-up");
    fireEvent.change(screen.getByLabelText(/Companies you'd like/), {
      target: { value: "Shopify, , Wealthsimple" },
    });
    next();

    await heading(7);
    await screen.findByLabelText("$125,000 or more");
    choose("$125,000 or more");
    next();

    await heading(8);
    expect(screen.getByText(/Three left/)).toBeTruthy();
    choose("Prepare each one and I approve");
    next();

    await heading(9);
    choose("Up to 15");
    next();

    await heading(10);
    fireEvent.click(screen.getByRole("button", { name: "Add it later" }));

    await screen.findByRole("heading", { name: /You're all set/ });
    expect(progress()).toBe(100);
    next();
    expect(done).toHaveBeenCalledWith(
      expect.objectContaining({ next_step: 11 }),
    );
    expect(answers(calls)).toEqual([
      ["PUT /api/v1/profile/answers/1", { value: "now" }],
      ["PUT /api/v1/profile/answers/2", { value: "work_permit" }],
      ["PUT /api/v1/profile/answers/3", { roles: ["data-scientist"] }],
      ["PUT /api/v1/profile/answers/4", { value: "mid" }],
      ["PUT /api/v1/profile/answers/5", { mode: "both", city: "toronto-on" }],
      [
        "PUT /api/v1/profile/answers/6",
        { kind: "startup", companies: ["Shopify", "Wealthsimple"] },
      ],
      ["PUT /api/v1/profile/answers/7", { floor: 125000 }],
      ["PUT /api/v1/profile/answers/8", { value: "copilot" }],
      ["PUT /api/v1/profile/answers/9", { value: 15 }],
      ["PUT /api/v1/profile/answers/10", { value: "later" }],
    ]);
  });

  it("offers the waitlist when no role fits, and goes back to change an answer", async () => {
    const start: ProfileState = {
      ...empty,
      profile: {
        ...empty.profile,
        search_stage: "later",
        work_status: "citizen_pr",
      },
      next_step: 3,
    };
    const { calls, control } = server(start);
    render(<Onboarding initial={start} onDone={vi.fn()} />);
    await heading(3);
    const input = await screen.findByRole("combobox", { name: "Add a role" });
    fireEvent.focus(input);
    fireEvent.change(input, { target: { value: "nurse" } });
    fireEvent.click(
      await screen.findByRole("button", { name: "Join the waitlist" }),
    );
    fireEvent.change(screen.getByLabelText("What role are you looking for?"), {
      target: { value: "Nurse" },
    });
    fireEvent.click(
      screen.getByRole("button", { name: "Add me to the waitlist" }),
    );
    expect((await screen.findByRole("status")).textContent).toContain("Thanks");
    expect(answers(calls).at(-1)).toEqual([
      "PUT /api/v1/profile/answers/3",
      { roles: [], waitlist: "Nurse" },
    ]);
    await heading(3);

    // Back shows the earlier answer chosen; a refused answer says why and stays.
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    await heading(2);
    expect(
      screen.getByLabelText("Citizen or permanent resident"),
    ).toHaveProperty("checked", true);
    control.fail = true;
    next();
    expect((await screen.findByRole("alert")).textContent).toBe(
      "Choose one of the options.",
    );
    await heading(2);
    await act(async () => next());
    await heading(3);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("asks for a city only when one is needed", async () => {
    const { calls } = server();
    render(
      <Onboarding
        initial={{
          ...empty,
          profile: { ...empty.profile, family: "finance" },
          next_step: 5,
        }}
        onDone={vi.fn()}
      />,
    );
    await heading(5);
    choose("Remote within Canada");
    expect(screen.queryByRole("combobox", { name: "City" })).toBeNull();
    expect(screen.getByRole("button", { name: "Continue" })).toHaveProperty(
      "disabled",
      false,
    );
    choose("In a city, on-site or hybrid");
    const city = await screen.findByRole("combobox", { name: "City" });
    fireEvent.focus(city);
    fireEvent.change(city, { target: { value: "paris" } });
    fireEvent.click(
      await screen.findByRole("button", { name: "Work remotely instead" }),
    );
    expect(screen.getByLabelText("Remote within Canada")).toHaveProperty(
      "checked",
      true,
    );
    next();
    await heading(6);
    expect(answers(calls)).toEqual([
      ["PUT /api/v1/profile/answers/5", { mode: "remote" }],
    ]);
  });

  it("offers the employer kinds of the finance family", async () => {
    server();
    render(
      <Onboarding
        initial={{
          ...empty,
          profile: { ...empty.profile, family: "finance" },
          next_step: 6,
        }}
        onDone={vi.fn()}
      />,
    );
    await heading(6);
    for (const label of [
      "A bank, an insurer or a pension fund",
      "An accounting firm",
      "The finance team of a company",
    ]) {
      expect(screen.getByLabelText(label)).toBeTruthy();
    }
  });
});

describe("the CV", () => {
  const atTen: ProfileState = { ...empty, next_step: 10 };

  it("uploads a file, shows the reading stages, then the profile strength", async () => {
    const { calls, control } = server(atTen);
    control.stages = ["reading", "understanding", "done"];
    control.matches = [1, 2, 3, 4].map((n) => ({
      id: `j${n}`,
      title: `Role ${n}`,
      employer: "Faire",
      location: "Toronto, ON",
      remote: false,
      url: "https://jobs.example",
      pay_min: null,
      pay_max: null,
      posted_on: null,
      reason: `Reason ${n}.`,
    }));
    const done = vi.fn();
    render(<Onboarding initial={atTen} onDone={done} />);
    await heading(10);
    const file = new File(["%PDF-1.7"], "Ada CV.pdf", {
      type: "application/pdf",
    });
    const input = screen.getByLabelText("CV file") as HTMLInputElement;
    const picker = vi.spyOn(input, "click");
    next("Upload your CV");
    expect(picker).toHaveBeenCalled();
    fireEvent.change(input, { target: { files: [file] } });
    await screen.findByRole("heading", { name: "Reading your CV" });
    expect(screen.getByText("Received")).toBeTruthy();
    await screen.findByRole(
      "heading",
      { name: /You're all set/ },
      { timeout: 4000 },
    );
    expect(screen.getByText("Your profile is 54% complete.")).toBeTruthy();
    const first = await screen.findByRole("list", {
      name: "Your first matches",
    });
    expect(first.querySelectorAll("li")).toHaveLength(3);
    expect(
      screen.getByRole("list", { name: "Ways to raise it" }).textContent,
    ).toContain("Add a project");
    const upload = calls.find((call) => call.key === "PUT /api/v1/profile/cv");
    expect(upload).toBeTruthy();
    const init = (vi
      .mocked(fetch)
      .mock.calls.find(
        ([path, request]) =>
          path === "/api/v1/profile/cv" &&
          (request as RequestInit).method === "PUT",
      ) ?? [])[1] as RequestInit;
    expect((init.headers as Record<string, string>)["X-Filename"]).toBe(
      "Ada%20CV.pdf",
    );
    expect(init.body).toBe(file);
    next();
    expect(done).toHaveBeenCalledWith(
      expect.objectContaining({ next_step: 11 }),
    );
  });

  it("pastes the text, says when a file is refused, and tells when reading waits", async () => {
    const { calls, control } = server(atTen);
    render(<Onboarding initial={atTen} onDone={vi.fn()} />);
    await heading(10);
    control.fail = true;
    fireEvent.change(screen.getByLabelText("CV file"), {
      target: { files: [new File(["<html>"], "cv.html")] },
    });
    expect((await screen.findByRole("alert")).textContent).toContain(
      "OpenDocument (.odt)",
    );

    control.stages = ["queued"];
    // One primary action at a time: uploading, or, after choosing to paste, the text.
    const primary = () =>
      [...document.querySelectorAll(".button-primary")].map(
        (button) => button.textContent,
      );
    expect(primary()).toEqual(["Upload your CV"]);
    fireEvent.click(
      screen.getByRole("button", { name: "Paste the text instead" }),
    );
    expect(primary()).toEqual(["Use this text"]);
    // And the way back to a file.
    fireEvent.click(
      screen.getByRole("button", { name: "Upload a file instead" }),
    );
    expect(primary()).toEqual(["Upload your CV"]);
    fireEvent.click(
      screen.getByRole("button", { name: "Paste the text instead" }),
    );
    const use = screen.getByRole("button", { name: "Use this text" });
    expect(use).toHaveProperty("disabled", true);
    fireEvent.change(screen.getByLabelText("Your CV as text"), {
      target: { value: "Ada Lovelace, data scientist" },
    });
    fireEvent.click(use);
    await screen.findByRole("heading", { name: /You're all set/ });
    expect(
      screen.getByText("We'll read your CV shortly. You can carry on."),
    ).toBeTruthy();
    expect(await screen.findByText(/No open roles fit yet/)).toBeTruthy();
    expect(
      calls.find((call) => call.key === "POST /api/v1/profile/cv/text")?.body,
    ).toEqual({
      text: "Ada Lovelace, data scientist",
    });
  });
});

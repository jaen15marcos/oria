import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Settings } from "./Settings";

const ada = { id: "1", email: "ada@example.ca", role: "candidate" };

const profile = {
  search_stage: "now",
  work_status: "citizen_pr",
  requires_fee_waiver: false,
  roles: ["data-scientist", "data-analyst"],
  waitlist: null,
  family: "tech" as const,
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

it("groups the account, the emails and the person's data, with the way back", () => {
  render(
    <Settings
      user={ada}
      profile={profile}
      emails
      onEmails={vi.fn()}
      onSignedOut={vi.fn()}
    />,
  );
  expect(
    screen.getByRole("heading", { level: 1, name: "Settings" }),
  ).toBeTruthy();
  expect(
    screen.getByRole("link", { name: "Matches" }).getAttribute("href"),
  ).toBe("/");
  expect(screen.getByRole("list", { name: "Account" }).textContent).toBe(
    "Email ada@example.ca",
  );
  // What the one switch covers is said under it, in the owner's schedule.
  expect(
    screen.getByText(
      "A summary every two weeks while you use the app. If you are away, one reminder after 3 days and one after 7, then none.",
    ),
  ).toBeTruthy();
  const download = screen.getByRole("link", { name: "Download my data" });
  expect(download.getAttribute("href")).toBe("/api/v1/me/export");
  expect(download.hasAttribute("download")).toBe(true);
  // No sheet until it is asked for.
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("turns the emails off, and back on when the server refuses", async () => {
  let status = 204;
  const calls = server({
    "PUT /api/v1/me/email": () =>
      status === 204
        ? { status }
        : {
            status,
            body: { error: { code: "internal", message: "Not saved." } },
          },
  });
  const onEmails = vi.fn();
  render(
    <Settings
      user={ada}
      profile={profile}
      emails
      onEmails={onEmails}
      onSignedOut={vi.fn()}
    />,
  );
  const toggle = screen.getByRole("switch", {
    name: "Email me",
  }) as HTMLInputElement;
  expect(toggle.checked).toBe(true);
  fireEvent.click(toggle);
  await waitFor(() => expect(onEmails).toHaveBeenCalledWith(false));
  expect(calls.at(-1)).toEqual({
    key: "PUT /api/v1/me/email",
    body: { reminders: false },
  });
  expect(toggle.checked).toBe(false);

  status = 500;
  fireEvent.click(toggle);
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toBe("Not saved."),
  );
  // Not saved: the switch shows what the server holds, and the app is not told.
  expect(toggle.checked).toBe(false);
  expect(onEmails).toHaveBeenCalledTimes(1);
});

it("signs out, or says why it could not", async () => {
  let status = 500;
  server({
    "POST /api/v1/auth/sign-out": () =>
      status === 204
        ? { status }
        : {
            status,
            body: { error: { code: "internal", message: "Something broke." } },
          },
  });
  const onSignedOut = vi.fn();
  render(
    <Settings
      user={ada}
      profile={profile}
      emails
      onEmails={vi.fn()}
      onSignedOut={onSignedOut}
    />,
  );
  fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Something broke.",
  );
  expect(onSignedOut).not.toHaveBeenCalled();
  status = 204;
  fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
  await waitFor(() => expect(onSignedOut).toHaveBeenCalledTimes(1));
});

it("asks for the email address before deleting, in a sheet that can be left", async () => {
  const calls = server({ "DELETE /api/v1/me": () => ({ status: 204 }) });
  const onSignedOut = vi.fn();
  render(
    <Settings
      user={ada}
      profile={profile}
      emails
      onEmails={vi.fn()}
      onSignedOut={onSignedOut}
    />,
  );
  fireEvent.click(screen.getByRole("button", { name: "Delete account" }));
  const sheet = await screen.findByRole("dialog", { name: "Delete account" });
  expect(sheet.textContent).toContain("It cannot be undone.");
  const confirm = screen.getByRole("button", { name: "Delete my account" });
  expect(confirm).toHaveProperty("disabled", true);
  fireEvent.change(screen.getByLabelText("Type ada@example.ca to confirm"), {
    target: { value: "ada@example.ca" },
  });
  expect(confirm).toHaveProperty("disabled", false);
  fireEvent.click(confirm);
  await waitFor(() => expect(onSignedOut).toHaveBeenCalledTimes(1));
  expect(calls).toEqual([
    { key: "DELETE /api/v1/me", body: { email: "ada@example.ca" } },
  ]);
});

it("shows each answer in a few words, with the way to change it", () => {
  window.history.replaceState(null, "", "/settings");
  render(
    <Settings
      user={ada}
      profile={profile}
      emails
      onEmails={vi.fn()}
      onSignedOut={vi.fn()}
    />,
  );
  const rows = [
    ...screen.getByRole("list", { name: "Your answers" }).querySelectorAll("a"),
  ];
  expect(
    rows.map((row) => [row.textContent, row.getAttribute("href")]),
  ).toEqual([
    ["Your search Applying now", "/settings/answers/1"],
    ["Work status Citizen or permanent resident", "/settings/answers/2"],
    ["Roles 2 roles", "/settings/answers/3"],
    ["Experience 2 to 7 years", "/settings/answers/4"],
    ["Where Remote within Canada", "/settings/answers/5"],
    ["Employers A start-up", "/settings/answers/6"],
    ["Pay $100,000 or more", "/settings/answers/7"],
    ["Your agent Prepare each one and I approve", "/settings/answers/8"],
    ["Applications a week Up to 15", "/settings/answers/9"],
  ]);
  expect(
    screen.getByText("Change one and your matches follow on your next visit."),
  ).toBeTruthy();
  // The CV is changed from a row of its own.
  expect(
    screen.getByRole("link", { name: "Add a new CV" }).getAttribute("href"),
  ).toBe("/settings/answers/10");
  // A row opens its question without loading the page again.
  fireEvent.click(rows[6] as HTMLElement);
  expect(window.location.pathname).toBe("/settings/answers/7");
  window.history.replaceState(null, "", "/");
});

it("says so when an answer is missing, in the same place", () => {
  render(
    <Settings
      user={ada}
      profile={{ ...profile, roles: ["accountant"], employer_kind: null }}
      emails
      onEmails={vi.fn()}
      onSignedOut={vi.fn()}
    />,
  );
  const list = screen.getByRole("list", { name: "Your answers" });
  expect(list.textContent).toContain("Roles 1 role");
  expect(list.textContent).toContain("Employers Not answered");
});

import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { rememberChannel } from "./channel";
import { ToastProvider } from "./components/Toast";
import { Link, navigate } from "./router";

type Reply = { status: number; body?: unknown };
type Routes = Record<string, Reply | ((body: unknown) => Reply)>;

const ada = { id: "1", email: "ada@example.ca", role: "candidate" };

/** A profile with every question answered. */
export const completeProfile = {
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
    pay_floor: 125000,
    agent_mode: "copilot",
    weekly_applications: 15,
    cv_later: true,
    complete: true,
    reminders: true,
  },
  next_step: 11,
};

/** Answers fetch from a table of "METHOD /path" to replies; anything else is a 404. */
function server(routes: Routes) {
  const calls: { key: string; body: unknown }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init: RequestInit) => {
      const key = `${init.method} ${path}`;
      const body = init.body ? JSON.parse(init.body as string) : undefined;
      calls.push({ key, body });
      const route =
        routes[key] ??
        (key === "GET /api/v1/profile"
          ? { status: 200, body: completeProfile }
          : key === "POST /api/v1/matches/refresh"
            ? { status: 200, body: { matches: [], ran_at: null } }
            : undefined);
      const reply =
        typeof route === "function"
          ? route(body)
          : (route ?? {
              status: 404,
              body: { error: { code: "not_found", message: "No." } },
            });
      return new Response(
        reply.status === 204 ? null : JSON.stringify(reply.body),
        { status: reply.status },
      );
    }),
  );
  return calls;
}

const signedOut: Reply = {
  status: 401,
  body: { error: { code: "unauthenticated", message: "Sign in to continue." } },
};

function type(label: RegExp, value: string) {
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
}

beforeEach(() => window.history.replaceState(null, "", "/"));
afterEach(() => vi.unstubAllGlobals());

// The app as `main.tsx` mounts it: the screens say what they did in a toast.
const show = () =>
  render(
    <ToastProvider>
      <App />
    </ToastProvider>,
  );

describe("App", () => {
  it("shows a visitor the first page, whose way in leads to sign-in, and signs them in", async () => {
    const calls = server({
      "GET /api/v1/me": signedOut,
      "POST /api/v1/auth/sign-in": { status: 200, body: { user: ada } },
    });
    show();
    await screen.findByRole("heading", {
      level: 1,
      name: "The world is for the brave.",
    });
    expect(window.location.pathname).toBe("/");
    const [signIn] = screen.getAllByRole("link", { name: "Sign in" });
    fireEvent.click(signIn as HTMLElement);
    await screen.findByRole("heading", { level: 1, name: "Sign in" });
    expect(window.location.pathname).toBe("/sign-in");
    // The product's name leads back to the first page.
    expect(
      screen
        .getByRole("link", { name: "oria, first page" })
        .getAttribute("href"),
    ).toBe("/");

    type(/email/i, "ada@example.ca");
    type(/password/i, "a long enough password");
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    await screen.findByRole("heading", { name: "Your matches" });
    expect(window.location.pathname).toBe("/");
    // The first page counted the visit once (a number for the owner), then the sign-in.
    expect(
      calls.filter((call) => call.key === "POST /api/v1/visit"),
    ).toHaveLength(1);
    expect(calls.find((call) => call.key.includes("/auth/"))).toEqual({
      key: "POST /api/v1/auth/sign-in",
      body: { email: "ada@example.ca", password: "a long enough password" },
    });
    sessionStorage.clear();
  });

  it("sends a visitor who asks for a screen of the app to sign-in", async () => {
    server({ "GET /api/v1/me": signedOut });
    window.history.replaceState(null, "", "/settings");
    show();
    await screen.findByRole("heading", { level: 1, name: "Sign in" });
    expect(window.location.pathname).toBe("/sign-in");
  });

  it("opens a colleague's invitation again once the visitor has signed in", async () => {
    let me: Reply = signedOut;
    server({
      "GET /api/v1/me": () => me,
      "POST /api/v1/auth/sign-in": () => {
        me = { status: 200, body: { user: ada } };
        return { status: 200, body: { user: ada } };
      },
      "GET /api/v1/employer/join/t1": () => ({
        status: 200,
        body: { invite: { company: "Northwind Traders", role: "recruiter" } },
      }),
    });
    window.history.replaceState(null, "", "/employer/join/t1");
    show();
    await screen.findByRole("heading", { level: 1, name: "Sign in" });
    type(/email/i, "ada@example.ca");
    type(/password/i, "a long enough password");
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    await screen.findByRole("button", { name: "Join Northwind Traders" });
    expect(window.location.pathname).toBe("/employer/join/t1");
    // Kept once: it does not come back on a later sign-in.
    expect(sessionStorage.getItem("oria.after-sign-in")).toBeNull();
  });

  it("opens the stop link of an email without signing in", async () => {
    server({
      "GET /api/v1/me": signedOut,
      "GET /api/v1/emails/stop/3f2b": () => ({
        status: 200,
        body: { on: true },
      }),
    });
    window.history.replaceState(null, "", "/stop/3f2b");
    show();
    await screen.findByRole("heading", {
      level: 1,
      name: "Stop emails from oria?",
    });
    expect(window.location.pathname).toBe("/stop/3f2b");
  });

  it("shows the server's answer for wrong credentials and a locked address", async () => {
    let reply: Reply = {
      status: 401,
      body: {
        error: {
          code: "wrong_credentials",
          message: "That email and password do not match an account.",
        },
      },
    };
    server({
      "GET /api/v1/me": signedOut,
      "POST /api/v1/auth/sign-in": () => reply,
    });
    window.history.replaceState(null, "", "/sign-in");
    show();
    await screen.findByRole("heading", { name: "Sign in" });
    type(/email/i, "ada@example.ca");
    type(/password/i, "wrong");
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect((await screen.findByRole("alert")).textContent).toBe(
      "That email and password do not match an account.",
    );
    expect(screen.getByRole("button", { name: "Sign in" })).toHaveProperty(
      "disabled",
      false,
    );

    reply = {
      status: 429,
      body: {
        error: { code: "too_many_attempts", message: "Too many attempts." },
      },
    };
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    await waitFor(() =>
      expect(screen.getByRole("alert").textContent).toBe("Too many attempts."),
    );
  });

  it("checks the fields before calling the server", async () => {
    const calls = server({ "GET /api/v1/me": signedOut });
    window.history.replaceState(null, "", "/sign-up");
    show();
    await screen.findByRole("heading", { name: "Create your account" });
    const button = screen.getByRole("button", { name: "Create account" });

    fireEvent.click(button);
    expect(await screen.findByText("Enter your email address.")).toBeTruthy();
    type(/email/i, "not an address");
    fireEvent.click(button);
    expect(
      await screen.findByText("Enter an email address like name@example.ca."),
    ).toBeTruthy();
    type(/email/i, "ada@example.ca");
    type(/password/i, "short");
    fireEvent.click(button);
    expect(await screen.findByText("Use at least 10 characters.")).toBeTruthy();
    type(/password/i, "a long enough password");
    fireEvent.click(button);
    expect(
      await screen.findByText(
        "Confirm that you are 16 or older to create an account.",
      ),
    ).toBeTruthy();
    expect(
      screen.getByLabelText("I am 16 or older").getAttribute("aria-invalid"),
    ).toBe("true");
    expect(
      screen.getByLabelText(/password/i).getAttribute("autocomplete"),
    ).toBe("new-password");
    expect(calls.map((call) => call.key)).toEqual(["GET /api/v1/me"]);
  });

  it("asks for a password on sign-in, and puts a taken address on its field", async () => {
    server({
      "GET /api/v1/me": signedOut,
      "POST /api/v1/auth/sign-up": {
        status: 409,
        body: {
          error: {
            code: "email_taken",
            message:
              "An account with this email already exists. Sign in instead.",
          },
        },
      },
    });
    window.history.replaceState(null, "", "/sign-in");
    show();
    await screen.findByRole("heading", { name: "Sign in" });
    type(/email/i, "ada@example.ca");
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect(await screen.findByText("Enter your password.")).toBeTruthy();

    fireEvent.click(screen.getByRole("link", { name: "Create an account" }));
    await screen.findByRole("heading", { name: "Create your account" });
    expect(window.location.pathname).toBe("/sign-up");
    type(/email/i, "ada@example.ca");
    type(/password/i, "a long enough password");
    fireEvent.click(screen.getByLabelText("I am 16 or older"));
    fireEvent.click(screen.getByRole("button", { name: "Create account" }));
    const message = await screen.findByText(/already exists/);
    expect(
      screen.getByLabelText(/email/i).getAttribute("aria-describedby"),
    ).toBe(message.closest("p")?.id);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("signs up, then signs out back to sign-in", async () => {
    let out: Reply = {
      status: 500,
      body: { error: { code: "internal", message: "Something broke." } },
    };
    const calls = server({
      "GET /api/v1/me": signedOut,
      "POST /api/v1/auth/sign-up": { status: 201, body: { user: ada } },
      "POST /api/v1/auth/sign-out": () => out,
    });
    // Arrived by a tagged link earlier in this visit (main.tsx keeps the tag).
    rememberChannel("?ref=campus-fair");
    window.history.replaceState(null, "", "/sign-up");
    show();
    await screen.findByRole("heading", { name: "Create your account" });
    type(/email/i, "ada@example.ca");
    type(/password/i, "a long enough password");
    fireEvent.click(screen.getByLabelText("I am 16 or older"));
    fireEvent.change(
      screen.getByLabelText("Where did you hear about oria? (optional)"),
      { target: { value: "friend" } },
    );
    fireEvent.click(screen.getByRole("button", { name: "Create account" }));
    await screen.findByRole("heading", { name: "Your matches" });
    expect(
      calls.find((call) => call.key === "POST /api/v1/auth/sign-up")?.body,
    ).toMatchObject({ channel: "campus-fair", heard_from: "friend" });
    sessionStorage.clear();

    // The account is one tap away, not on the matches screen.
    expect(screen.queryByRole("button", { name: "Sign out" })).toBeNull();
    fireEvent.click(screen.getByRole("link", { name: "Settings" }));
    await screen.findByRole("heading", { level: 1, name: "Settings" });
    expect(window.location.pathname).toBe("/settings");
    expect(screen.getByText("ada@example.ca")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    expect((await screen.findByRole("alert")).textContent).toBe(
      "Something broke.",
    );
    out = { status: 204 };
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await screen.findByRole("heading", { name: "Sign in" });
    expect(window.location.pathname).toBe("/sign-in");
  });

  it("takes a signed-in user away from sign-in, and opens the gallery on /gallery", async () => {
    server({ "GET /api/v1/me": { status: 200, body: { user: ada } } });
    window.history.replaceState(null, "", "/sign-up");
    render(
      <ToastProvider>
        <App />
      </ToastProvider>,
    );
    await screen.findByRole("heading", { name: "Your matches" });
    expect(window.location.pathname).toBe("/");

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
    act(() => navigate("/gallery"));
    await screen.findByRole(
      "heading",
      { level: 1, name: "Components" },
      { timeout: 4000 },
    );
    act(() => window.history.back());
    await screen.findByRole("heading", { name: "Your matches" });
  });
});

describe("signed in", () => {
  it("asks the questions until the profile is complete, retrying a failed load", async () => {
    let reply: Reply = {
      status: 503,
      body: { error: { code: "unavailable", message: "Down for a moment." } },
    };
    server({
      "GET /api/v1/me": { status: 200, body: { user: ada } },
      "GET /api/v1/profile": () => reply,
      "GET /api/v1/reference/roles": {
        status: 200,
        body: { families: [], roles: [] },
      },
    });
    show();
    // A 503 is asked again once, about a second later, before it is shown.
    expect(
      (await screen.findByRole("alert", undefined, { timeout: 3000 }))
        .textContent,
    ).toBe("Down for a moment.");
    reply = {
      status: 200,
      body: {
        ...completeProfile,
        profile: { ...completeProfile.profile, complete: false },
        next_step: 3,
      },
    };
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await screen.findByRole("heading", { name: /^Step 3 of 10/ });
  });

  it("signs out when the session has gone while loading the profile", async () => {
    server({
      "GET /api/v1/me": { status: 200, body: { user: ada } },
      "GET /api/v1/profile": signedOut,
    });
    show();
    // Sign-in, not the first page: the person was using the app.
    await screen.findByRole("heading", { name: "Sign in" });
    expect(window.location.pathname).toBe("/sign-in");
  });

  it("opens one question again from its address, and only the ten there are", async () => {
    server({ "GET /api/v1/me": { status: 200, body: { user: ada } } });
    window.history.replaceState(null, "", "/settings/answers/4");
    show();
    await screen.findByRole("heading", {
      level: 1,
      name: "How much experience?",
    });
    expect(screen.getByRole("button", { name: "Save" })).toBeTruthy();
    cleanup();
    window.history.replaceState(null, "", "/settings/answers/10");
    show();
    await screen.findByRole("heading", { level: 1, name: "Add a new CV" });
    cleanup();
    // There is no eleventh: the address leads home.
    window.history.replaceState(null, "", "/settings/answers/11");
    show();
    await screen.findByRole("heading", { name: "Your matches" });
  });

  it("deletes the account only once its email address is typed", async () => {
    let reply: Reply = {
      status: 500,
      body: { error: { code: "internal", message: "Not now." } },
    };
    const calls = server({
      "GET /api/v1/me": { status: 200, body: { user: ada } },
      "DELETE /api/v1/me": () => reply,
    });
    const deletes = () =>
      calls.filter((call) => call.key === "DELETE /api/v1/me");
    window.history.replaceState(null, "", "/settings");
    show();
    fireEvent.click(
      await screen.findByRole("button", { name: "Delete account" }),
    );
    // A way out that deletes nothing.
    fireEvent.click(screen.getByRole("button", { name: "Keep my account" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(deletes()).toHaveLength(0);

    fireEvent.click(screen.getByRole("button", { name: "Delete account" }));
    const confirm = () =>
      screen.getByRole("button", { name: "Delete my account" });
    // Nothing typed, then someone else's address: the button stays off, and pressing
    // Enter in the field sends nothing.
    expect(confirm()).toHaveProperty("disabled", true);
    type(/to confirm/, "grace@example.ca");
    expect(confirm()).toHaveProperty("disabled", true);
    fireEvent.submit(screen.getByLabelText(/to confirm/));
    expect(deletes()).toHaveLength(0);

    // Their own, typed as people type.
    type(/to confirm/, " Ada@Example.ca ");
    expect(confirm()).toHaveProperty("disabled", false);
    fireEvent.click(confirm());
    expect((await screen.findByRole("alert")).textContent).toBe("Not now.");
    // (An email field drops the spaces around what is typed.)
    expect(deletes()[0]?.body).toEqual({ email: "Ada@Example.ca" });
    reply = { status: 204 };
    fireEvent.click(confirm());
    await screen.findByRole("heading", { name: "Sign in" });
  });
});

describe("router", () => {
  it("leaves modified clicks and same-path navigation to the browser", () => {
    render(<Link to="/elsewhere">Elsewhere</Link>);
    const link = screen.getByRole("link", { name: "Elsewhere" });
    expect(link.getAttribute("href")).toBe("/elsewhere");
    const pushed = vi.spyOn(window.history, "pushState");
    fireEvent.click(link, { metaKey: true });
    expect(pushed).not.toHaveBeenCalled();
    navigate("/");
    expect(pushed).not.toHaveBeenCalled();
    fireEvent.click(link);
    expect(pushed).toHaveBeenCalledTimes(1);
    expect(window.location.pathname).toBe("/elsewhere");
    pushed.mockRestore();
  });
});

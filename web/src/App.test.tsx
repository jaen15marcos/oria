import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { ToastProvider } from "./components/Toast";
import { Link, navigate } from "./router";

type Reply = { status: number; body?: unknown };
type Routes = Record<string, Reply | ((body: unknown) => Reply)>;

const ada = { id: "1", email: "ada@example.ca", role: "candidate" };

/** Answers fetch from a table of "METHOD /path" to replies; anything else is a 404. */
function server(routes: Routes) {
  const calls: { key: string; body: unknown }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init: RequestInit) => {
      const key = `${init.method} ${path}`;
      const body = init.body ? JSON.parse(init.body as string) : undefined;
      calls.push({ key, body });
      const route = routes[key];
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

describe("App", () => {
  it("sends a visitor to sign-in, and signs them in", async () => {
    const calls = server({
      "GET /api/v1/me": signedOut,
      "POST /api/v1/auth/sign-in": { status: 200, body: { user: ada } },
    });
    render(<App />);
    await screen.findByRole("heading", { level: 1, name: "Sign in" });
    expect(window.location.pathname).toBe("/sign-in");

    type(/email/i, "ada@example.ca");
    type(/password/i, "a long enough password");
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    await screen.findByText("Signed in as ada@example.ca.");
    expect(window.location.pathname).toBe("/");
    expect(calls.at(-1)).toEqual({
      key: "POST /api/v1/auth/sign-in",
      body: { email: "ada@example.ca", password: "a long enough password" },
    });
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
    render(<App />);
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
    render(<App />);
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
    render(<App />);
    await screen.findByRole("heading", { name: "Sign in" });
    type(/email/i, "ada@example.ca");
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect(await screen.findByText("Enter your password.")).toBeTruthy();

    fireEvent.click(screen.getByRole("link", { name: "Create an account" }));
    await screen.findByRole("heading", { name: "Create your account" });
    expect(window.location.pathname).toBe("/sign-up");
    type(/email/i, "ada@example.ca");
    type(/password/i, "a long enough password");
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
    server({
      "GET /api/v1/me": signedOut,
      "POST /api/v1/auth/sign-up": { status: 201, body: { user: ada } },
      "POST /api/v1/auth/sign-out": () => out,
    });
    window.history.replaceState(null, "", "/sign-up");
    render(<App />);
    await screen.findByRole("heading", { name: "Create your account" });
    type(/email/i, "ada@example.ca");
    type(/password/i, "a long enough password");
    fireEvent.click(screen.getByRole("button", { name: "Create account" }));
    await screen.findByRole("heading", { name: "You're in" });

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
    await screen.findByRole("heading", { name: "You're in" });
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
    await screen.findByRole("heading", { name: "You're in" });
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

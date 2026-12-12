import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ApiError,
  BUSY_RETRY_MS,
  UNREACHABLE,
  account,
  api,
  askAhead,
  profile,
} from "./api";

afterEach(() => vi.unstubAllGlobals());

function answer(status: number, body?: unknown, raw?: string) {
  const fetch = vi.fn(
    async () =>
      new Response(status === 204 ? null : (raw ?? JSON.stringify(body)), {
        status,
      }),
  );
  vi.stubGlobal("fetch", fetch);
  return fetch;
}

describe("api", () => {
  const busy = () =>
    new Response(
      JSON.stringify({ error: { code: "busy", message: "Very busy." } }),
      { status: 503 },
    );

  it("asks again once, a moment later, when a read is answered busy", async () => {
    vi.useFakeTimers();
    const fetch = vi
      .fn()
      .mockResolvedValueOnce(busy())
      .mockResolvedValueOnce(new Response(JSON.stringify({ ok: 1 })));
    vi.stubGlobal("fetch", fetch);
    const answered = api<{ ok: number }>("/api/v1/matches");
    await vi.advanceTimersByTimeAsync(BUSY_RETRY_MS * 2);
    await expect(answered).resolves.toEqual({ ok: 1 });
    expect(fetch).toHaveBeenCalledTimes(2);
    vi.useRealTimers();
  });

  it("says busy if the second ask is busy too, and never sends a POST twice", async () => {
    vi.useFakeTimers();
    const fetch = vi.fn(async () => busy());
    vi.stubGlobal("fetch", fetch);
    const put = api("/api/v1/cv", { method: "PUT", body: {} }).catch((e) => e);
    await vi.advanceTimersByTimeAsync(BUSY_RETRY_MS * 2);
    const error = await put;
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 503, code: "busy" });
    expect(fetch).toHaveBeenCalledTimes(2);
    fetch.mockClear();
    const post = await api("/api/v1/matches/refresh", { method: "POST" }).catch(
      (e) => e,
    );
    expect(post).toMatchObject({ status: 503, code: "busy" });
    expect(fetch).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });

  it("sends JSON with the session cookie and returns the body", async () => {
    const fetch = answer(200, {
      user: { id: "1", email: "a@b.ca", role: "candidate" },
    });
    const user = await account.signIn("a@b.ca", "secret password");
    expect(user.email).toBe("a@b.ca");
    const [path, init] = fetch.mock.calls[0] as unknown as [
      string,
      RequestInit,
    ];
    expect(path).toBe("/api/v1/auth/sign-in");
    expect(init.method).toBe("POST");
    expect(init.credentials).toBe("same-origin");
    expect(init.body).toBe(
      JSON.stringify({ email: "a@b.ca", password: "secret password" }),
    );
    expect(init.headers).toMatchObject({ "Content-Type": "application/json" });
  });

  it("returns nothing for 204 and sends no body without one", async () => {
    const fetch = answer(204);
    await expect(account.signOut()).resolves.toBeUndefined();
    const [, init] = fetch.mock.calls[0] as unknown as [string, RequestInit];
    expect(init.body).toBeUndefined();
    expect(init.headers).not.toHaveProperty("Content-Type");
  });

  it("turns the server's error shape into an ApiError", async () => {
    answer(409, {
      error: { code: "email_taken", message: "Taken.", request_id: "x" },
    });
    const error = await account
      .signUp("a@b.ca", "long enough!", true)
      .catch((e) => e);
    expect(error).toBeInstanceOf(ApiError);
    const [, sent] = vi.mocked(fetch).mock.calls[0] as unknown as [
      string,
      RequestInit,
    ];
    expect(JSON.parse(sent.body as string)).toEqual({
      email: "a@b.ca",
      password: "long enough!",
      age_confirmed: true,
      // Where the person came from: nothing known, so nothing said.
      channel: null,
      heard_from: null,
    });
    expect(error).toMatchObject({
      status: 409,
      code: "email_taken",
      message: "Taken.",
    });
  });

  it("answers a plain message for an unreadable error or no network", async () => {
    answer(502, undefined, "<html>bad gateway</html>");
    await expect(api("/api/v1/me")).rejects.toMatchObject({
      status: 502,
      code: "unexpected",
      message: UNREACHABLE,
    });
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => Promise.reject(new TypeError("offline"))),
    );
    await expect(account.me()).rejects.toMatchObject({
      status: 0,
      code: "unreachable",
    });
  });
});

describe("asking ahead", () => {
  const session = { user: { id: "1", email: "a@b.ca", role: "candidate" } };
  const answers = (replies: Record<string, () => Response>) => {
    const fetch = vi.fn(async (path: string) => (replies[path] ?? no)());
    vi.stubGlobal("fetch", fetch);
    return fetch;
  };
  const no = () =>
    new Response(
      JSON.stringify({ error: { code: "unauthorized", message: "No." } }),
      { status: 401 },
    );
  const ok = (body: unknown) => () => new Response(JSON.stringify(body));
  afterEach(() => localStorage.clear());

  it("asks who is signed in as the page starts, and their answers too if someone was", async () => {
    const fetch = answers({
      "/api/v1/me": ok(session),
      "/api/v1/profile": ok({ profile: { complete: true }, next_step: 10 }),
    });
    // Nobody was signed in when this browser was last seen: only the first question.
    askAhead();
    expect(fetch.mock.calls.map(([path]) => path)).toEqual(["/api/v1/me"]);
    await expect(account.me()).resolves.toMatchObject({ email: "a@b.ca" });
    expect(fetch).toHaveBeenCalledTimes(1);
    // Now someone was: both leave together, and each is used once by the screen that asks.
    fetch.mockClear();
    askAhead();
    expect(fetch.mock.calls.map(([path]) => path)).toEqual([
      "/api/v1/me",
      "/api/v1/profile",
    ]);
    await account.me();
    await expect(profile.get()).resolves.toMatchObject({ next_step: 10 });
    expect(fetch).toHaveBeenCalledTimes(2);
    await profile.get();
    expect(fetch).toHaveBeenCalledTimes(3);
  });

  it("never hands one person what was asked ahead for another, or for nobody", async () => {
    localStorage.setItem("oria.signed-in", "1");
    const fetch = answers({});
    // The session had ended: both come back 401, and the hint goes.
    askAhead();
    await expect(account.me()).rejects.toMatchObject({ status: 401 });
    expect(localStorage.getItem("oria.signed-in")).toBeNull();
    // Signing in on the same page: the answers are asked for afresh, not the old 401.
    fetch.mockImplementation(async (path: string) =>
      path === "/api/v1/profile"
        ? ok({ profile: { complete: false }, next_step: 1 })()
        : ok(session)(),
    );
    await account.signIn("a@b.ca", "secret password");
    await expect(profile.get()).resolves.toMatchObject({ next_step: 1 });
    expect(localStorage.getItem("oria.signed-in")).toBe("1");
    await account.signOut().catch(() => undefined);
    expect(localStorage.getItem("oria.signed-in")).toBeNull();
  });
});

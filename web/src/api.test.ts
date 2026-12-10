import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, UNREACHABLE, account, api } from "./api";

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

/** One error shape for every failed call: the server's `{error:{code,message}}` (spec 7.2). */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

/** What to say when the server cannot be reached or answers something unreadable. */
export const UNREACHABLE =
  "Can't reach oria right now. Check your connection and try again.";

/**
 * Calls the API on this origin with the session cookie. Resolves to the parsed body (or
 * undefined for 204); rejects with an ApiError for any other answer.
 */
export async function api<T>(
  path: string,
  init: { method?: "GET" | "POST" | "PUT" | "DELETE"; body?: unknown } = {},
): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, {
      method: init.method ?? "GET",
      credentials: "same-origin",
      headers:
        init.body === undefined
          ? { Accept: "application/json" }
          : { Accept: "application/json", "Content-Type": "application/json" },
      body: init.body === undefined ? undefined : JSON.stringify(init.body),
    });
  } catch {
    throw new ApiError(0, "unreachable", UNREACHABLE);
  }
  if (response.status === 204) return undefined as T;
  const body: unknown = await response.json().catch(() => undefined);
  if (response.ok) return body as T;
  const error = (body as { error?: { code?: unknown; message?: unknown } })
    ?.error;
  if (typeof error?.code === "string" && typeof error.message === "string") {
    throw new ApiError(response.status, error.code, error.message);
  }
  throw new ApiError(response.status, "unexpected", UNREACHABLE);
}

export type User = { id: string; email: string; role: string };

export const account = {
  me: () => api<{ user: User }>("/api/v1/me").then((body) => body.user),
  signIn: (email: string, password: string) =>
    api<{ user: User }>("/api/v1/auth/sign-in", {
      method: "POST",
      body: { email, password },
    }).then((body) => body.user),
  signUp: (email: string, password: string) =>
    api<{ user: User }>("/api/v1/auth/sign-up", {
      method: "POST",
      body: { email, password },
    }).then((body) => body.user),
  signOut: () => api<undefined>("/api/v1/auth/sign-out", { method: "POST" }),
};

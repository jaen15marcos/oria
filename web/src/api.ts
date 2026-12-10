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
  signUp: (email: string, password: string, adult: boolean) =>
    api<{ user: User }>("/api/v1/auth/sign-up", {
      method: "POST",
      body: { email, password, adult },
    }).then((body) => body.user),
  signOut: () => api<undefined>("/api/v1/auth/sign-out", { method: "POST" }),
  deleteAccount: () => api<undefined>("/api/v1/me", { method: "DELETE" }),
};

/** The answers to the ten questions, as the server stores them (spec 3.2). */
export type Profile = {
  search_stage: string | null;
  work_status: string | null;
  requires_fee_waiver: boolean;
  roles: string[];
  waitlist: string | null;
  family: "tech" | "finance" | null;
  experience: string | null;
  location_mode: string | null;
  city: string | null;
  employer_kind: string | null;
  companies: string[];
  pay_floor: number | null;
  agent_mode: string | null;
  weekly_applications: number | null;
  cv_later: boolean;
  complete: boolean;
};

export type ProfileState = { profile: Profile; next_step: number };

export const profile = {
  get: () => api<ProfileState>("/api/v1/profile"),
  answer: (step: number, body: Record<string, unknown>) =>
    api<ProfileState>(`/api/v1/profile/answers/${step}`, {
      method: "PUT",
      body,
    }),
  payBands: () =>
    api<{ bands: [number, number, number]; from_postings: boolean }>(
      "/api/v1/profile/pay-bands",
    ),
};

export type RoleOption = { id: string; label: string; family: string };
export type CityOption = { id: string; label: string };

export const reference = {
  roles: () =>
    api<{ families: { id: string; label: string }[]; roles: RoleOption[] }>(
      "/api/v1/reference/roles",
    ),
  cities: () => api<{ cities: CityOption[] }>("/api/v1/reference/cities"),
};

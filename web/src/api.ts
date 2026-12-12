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

/** How long to wait before asking again after a 503 "busy": about a second, spread out. */
export const BUSY_RETRY_MS = 800;

/**
 * Sends a request on this origin with the session cookie and reads the answer. A 503 means
 * the server did nothing (it was overloaded, or its database restarted for a moment), so a
 * read or a change that is the same however often it is made (GET, PUT, DELETE) is asked
 * again once, a moment later. A POST is never sent twice.
 */
async function send<T>(path: string, init: RequestInit): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, { ...init, credentials: "same-origin" });
    if (response.status === 503 && init.method !== "POST") {
      await new Promise((done) =>
        setTimeout(done, BUSY_RETRY_MS + Math.random() * BUSY_RETRY_MS),
      );
      response = await fetch(path, { ...init, credentials: "same-origin" });
    }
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

/**
 * Calls the API on this origin with the session cookie. Resolves to the parsed body (or
 * undefined for 204); rejects with an ApiError for any other answer.
 */
export function api<T>(
  path: string,
  init: { method?: "GET" | "POST" | "PUT" | "DELETE"; body?: unknown } = {},
): Promise<T> {
  const early = init.method === undefined ? ahead.get(path) : undefined;
  if (early) {
    ahead.delete(path);
    return early as Promise<T>;
  }
  return send<T>(path, {
    method: init.method ?? "GET",
    headers:
      init.body === undefined
        ? { Accept: "application/json" }
        : { Accept: "application/json", "Content-Type": "application/json" },
    body: init.body === undefined ? undefined : JSON.stringify(init.body),
  });
}

/**
 * Answers asked for as the page starts, before the screens that need them exist, so that the
 * first requests of a visit travel together instead of one after the other: on a phone
 * connection each round trip saved is a fifth of a second (docs/LOAD.md). Each is used by the
 * next GET of its path, once.
 */
const ahead = new Map<string, Promise<unknown>>();

/** Not a secret, only a hint: whether this browser was signed in when last seen. */
const HINT = "oria.signed-in";
function remember(signedIn: boolean) {
  try {
    if (signedIn) localStorage.setItem(HINT, "1");
    else localStorage.removeItem(HINT);
  } catch {
    // No storage (private mode): nothing is asked ahead next time, and nothing breaks.
  }
}

/** Called once as the page starts: who is signed in and, if someone was, their answers. */
export function askAhead() {
  const ask = (path: string) => {
    const answer = send(path, { headers: { Accept: "application/json" } });
    // Whoever takes it handles its failure; left untaken, it must not be an unhandled one.
    answer.catch(() => undefined);
    ahead.set(path, answer);
  };
  ask("/api/v1/me");
  let hinted = false;
  try {
    hinted = localStorage.getItem(HINT) === "1";
  } catch {
    // As above.
  }
  if (hinted) ask("/api/v1/profile");
}

/** `features`: what is switched on for this person; a feature that is off is not offered. */
export type User = {
  id: string;
  email: string;
  role: string;
  features?: string[];
};

type Session = { user: User; features?: string[] };
const signedIn = (body: Session): User => ({
  ...body.user,
  features: body.features ?? [],
});

/** Someone else is signed in from now on, or nobody: what was asked ahead is not theirs. */
function changed<T>(signedIn: boolean) {
  return (answer: T): T => {
    ahead.clear();
    remember(signedIn);
    return answer;
  };
}

export const account = {
  me: () =>
    api<Session>("/api/v1/me").then(
      (body) => {
        remember(true);
        return signedIn(body);
      },
      (error: unknown) => {
        changed(false)(undefined);
        throw error;
      },
    ),
  signIn: (email: string, password: string) =>
    api<Session>("/api/v1/auth/sign-in", {
      method: "POST",
      body: { email, password },
    })
      .then(changed(true))
      .then(signedIn),
  /** `channel` and `heardFrom` say where the person came from (spec 13); both optional. */
  signUp: (
    email: string,
    password: string,
    ageConfirmed: boolean,
    channel: string | null = null,
    heardFrom: string | null = null,
  ) =>
    api<Session>("/api/v1/auth/sign-up", {
      method: "POST",
      body: {
        email,
        password,
        age_confirmed: ageConfirmed,
        channel,
        heard_from: heardFrom,
      },
    })
      .then(changed(true))
      .then(signedIn),
  signOut: () =>
    api<undefined>("/api/v1/auth/sign-out", { method: "POST" }).then(
      changed(false),
    ),
  /** `email` is the account's address as the person typed it: the server checks it. */
  deleteAccount: (email: string) =>
    api<undefined>("/api/v1/me", { method: "DELETE", body: { email } }).then(
      changed(false),
    ),
  /** Turns every email from the product on or off. */
  emails: (on: boolean) =>
    api<undefined>("/api/v1/me/email", {
      method: "PUT",
      body: { reminders: on },
    }),
  /** Everything held about the person, as one JSON file. */
  exportUrl: "/api/v1/me/export",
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
  reminders: boolean;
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

export type CvStatus =
  "received" | "reading" | "understanding" | "done" | "queued" | "failed";

export type CvState = {
  document: {
    id: string;
    filename: string | null;
    status: CvStatus;
    problem: string | null;
  } | null;
  strength: { percent: number; tips: string[] } | null;
};

export const cv = {
  get: () => api<CvState>("/api/v1/profile/cv"),
  paste: (text: string) =>
    api<CvState>("/api/v1/profile/cv/text", { method: "POST", body: { text } }),
  /** Sends the file itself as the body; the server reads its kind from its first bytes. */
  upload: (file: File) =>
    send<CvState>("/api/v1/profile/cv", {
      method: "PUT",
      headers: {
        Accept: "application/json",
        "X-Filename": encodeURIComponent(file.name),
      },
      body: file,
    }),
};

/** A role that fits, with the one sentence saying why (spec 3.4). */
export type Match = {
  id: string;
  title: string;
  employer: string;
  location: string;
  remote: boolean;
  url: string;
  pay_min: number | null;
  pay_max: number | null;
  posted_on: string | null;
  reason: string;
  /** The aggregator the posting came through, named beside it (its terms ask for that). */
  via?: string | null;
  /** The person kept it: it stays on the list for as long as the posting is open. */
  saved: boolean;
  /**
   * Where the posting came from: the employer posted it here, it was read from the
   * company's own careers site, or it came through an aggregator.
   */
  origin?: "employer" | "careers" | "aggregator";
  /** The person has said they applied: it is in their applications. */
  applied?: boolean;
};

/** What a person can say about a match; "none" takes a mark back. */
export type Mark = "saved" | "dismissed" | "none";

export type Matches = { matches: Match[]; ran_at: string | null };

export const matches = {
  get: () => api<Matches>("/api/v1/matches"),
  refresh: () => api<Matches>("/api/v1/matches/refresh", { method: "POST" }),
  /** Saves a match, turns it down or takes either back; answers the list as it now stands. */
  mark: (id: string, mark: Mark) =>
    api<Matches>(`/api/v1/matches/${encodeURIComponent(id)}/mark`, {
      method: "PUT",
      body: { mark },
    }),
  preview: () => api<{ count: number | null }>("/api/v1/profile/preview"),
};

/** A CV's content: the evidence read off the CV the person added, or their edit of it. */
export type CvContent = {
  summary?: string | null;
  experience: {
    employer: string;
    title: string;
    start?: string | null;
    end?: string | null;
    lines: string[];
  }[];
  education: {
    institution: string;
    credential?: string | null;
    year?: string | null;
  }[];
  skills: string[];
  projects: { name: string; lines: string[] }[];
};

/** What heads the page: the person types it, the CV's evidence does not hold it. */
export type CvContact = {
  name: string;
  email: string;
  phone: string;
  location: string;
  link: string;
};

export type Cv = {
  format: string;
  contact: CvContact;
  content: CvContent;
  /** The person has changed the content from what was read off their CV. */
  edited: boolean;
};

export const ownCv = {
  get: () => api<{ cv: Cv }>("/api/v1/cv").then((body) => body.cv),
  /** Keeps any of the three; `content: null` goes back to the CV as it was read. */
  save: (change: {
    format?: string;
    contact?: CvContact;
    content?: CvContent | null;
  }) =>
    api<{ cv: Cv }>("/api/v1/cv", { method: "PUT", body: change }).then(
      (body) => body.cv,
    ),
};

/** A role as an employer writes it (the server's `employer::posting::Posting`). */
export type PostingDetails = {
  title: string;
  department: string;
  employment_type:
    "full_time" | "part_time" | "contract" | "internship" | "temporary";
  workplace: "remote" | "hybrid" | "on_site";
  location: string;
  vacancies: number;
  overview: string;
  responsibilities: string[];
  required: string[];
  preferred: string[];
  skills: string[];
  min_years: number | null;
  education: string;
  certifications: string[];
  benefits: string;
  pay_min: number | null;
  pay_max: number | null;
  currency: "CAD" | "USD";
  /** Whether the posting is for a role open now; null until the employer says. */
  existing_vacancy: boolean | null;
  /** Whether the employer uses AI to screen, assess or select applicants. */
  uses_ai: boolean | null;
  industry: string;
  keywords: string[];
  apply_by: "link" | "email";
  apply_to: string;
  deadline: string | null;
  questions: string[];
  instructions: string;
  contact: string;
  /** Whom it is aimed at: the kind of role, the level, the place. Nothing else exists. */
  audience: {
    roles: string[];
    levels: ("early" | "mid" | "senior")[];
    cities: string[];
  };
};

export const EMPTY_POSTING: PostingDetails = {
  title: "",
  department: "",
  employment_type: "full_time",
  workplace: "on_site",
  location: "",
  vacancies: 1,
  overview: "",
  responsibilities: [],
  required: [],
  preferred: [],
  skills: [],
  min_years: null,
  education: "",
  certifications: [],
  benefits: "",
  pay_min: null,
  pay_max: null,
  currency: "CAD",
  existing_vacancy: null,
  uses_ai: null,
  industry: "",
  keywords: [],
  apply_by: "link",
  apply_to: "",
  deadline: null,
  questions: [],
  instructions: "",
  contact: "",
  audience: { roles: [], levels: [], cities: [] },
};

export type PostingStatus = "draft" | "published" | "paused" | "closed";

/** A posting as its editor needs it: the words, what is missing, what to reword. */
export type EmployerPosting = {
  id: string;
  company_id: string;
  status: PostingStatus;
  details: PostingDetails;
  views: number;
  applications: number;
  job_id: string | null;
  problems: { field: string; message: string }[];
  cautions: { phrase: string; why: string }[];
};

export type EmployerCompany = {
  id: string;
  name: string;
  website: string | null;
  description: string | null;
  /** The person's own standing: pending until oria has checked the claim. */
  status: "pending" | "verified";
  role: "admin" | "recruiter";
  verified: boolean;
  postings: {
    id: string;
    title: string;
    status: PostingStatus;
    views: number;
    applications: number;
    published_on: string | null;
    closes_on: string | null;
  }[];
};

/** A role posted here, as a candidate sees it. */
export type PostedJob = {
  status: PostingStatus;
  details: PostingDetails;
  published_on: string | null;
  company: {
    name: string;
    description: string | null;
    website: string | null;
    verified: boolean;
  };
};

type Companies = { companies: EmployerCompany[] };
const posted = (body: { posting: EmployerPosting }) => body.posting;

/** Why a person reports a posting; the server accepts these and nothing else. */
export const REPORT_REASONS = {
  scam: "It looks like a scam, or asks for money",
  discriminates: "It shuts people out unfairly",
  not_open: "The role is not real or no longer open",
  misleading: "The pay or the details are not true",
  other: "Something else",
} as const;
export type ReportReason = keyof typeof REPORT_REASONS;

/** Reporting a role: the role page's id, which is the role's or its posting's. */
export const reports = {
  send: (job: string, reason: ReportReason, details: string) =>
    api<{ reported: boolean }>(
      `/api/v1/jobs/${encodeURIComponent(job)}/report`,
      { method: "POST", body: { reason, details } },
    ),
};

/** The stop link at the foot of every email; it needs no sign-in. */
export const emails = {
  stopState: (token: string) =>
    api<{ on: boolean }>(`/api/v1/emails/stop/${encodeURIComponent(token)}`),
  stop: (token: string) =>
    api<{ on: boolean }>(`/api/v1/emails/stop/${encodeURIComponent(token)}`, {
      method: "POST",
    }),
};

/** Who acts for a company, and an admin's open invitation links. */
export type CompanyPeople = {
  members: { email: string; role: "admin" | "recruiter"; status: string }[];
  invites: { id: string; role: "admin" | "recruiter"; expires_on: string }[];
};

/** A new invitation; `token` is shown this once. */
export type Invite = {
  id: string;
  role: "admin" | "recruiter";
  expires_on: string;
  token: string;
};

export const employer = {
  people: (company: string) =>
    api<{ people: CompanyPeople }>(
      `/api/v1/employer/companies/${encodeURIComponent(company)}/people`,
    ).then((body) => body.people),
  invite: (company: string, role: "admin" | "recruiter") =>
    api<{ invite: Invite }>(
      `/api/v1/employer/companies/${encodeURIComponent(company)}/invites`,
      { method: "POST", body: { role } },
    ).then((body) => body.invite),
  withdraw: (invite: string) =>
    api<undefined>(`/api/v1/employer/invites/${encodeURIComponent(invite)}`, {
      method: "DELETE",
    }),
  joining: (token: string) =>
    api<{ invite: { company: string; role: "admin" | "recruiter" } }>(
      `/api/v1/employer/join/${encodeURIComponent(token)}`,
    ).then((body) => body.invite),
  join: (token: string) =>
    api<Companies>(`/api/v1/employer/join/${encodeURIComponent(token)}`, {
      method: "POST",
    }).then((body) => body.companies),
  overview: () =>
    api<Companies>("/api/v1/employer").then((body) => body.companies),
  createCompany: (company: {
    name: string;
    website: string;
    description: string;
  }) =>
    api<Companies>("/api/v1/employer/companies", {
      method: "POST",
      body: company,
    }).then((body) => body.companies),
  posting: (id: string) =>
    api<{ posting: EmployerPosting }>(
      `/api/v1/employer/postings/${encodeURIComponent(id)}`,
    ).then(posted),
  createPosting: (company: string, details: PostingDetails) =>
    api<{ posting: EmployerPosting }>(
      `/api/v1/employer/companies/${encodeURIComponent(company)}/postings`,
      { method: "POST", body: details },
    ).then(posted),
  savePosting: (id: string, details: PostingDetails) =>
    api<{ posting: EmployerPosting }>(
      `/api/v1/employer/postings/${encodeURIComponent(id)}`,
      { method: "PUT", body: details },
    ).then(posted),
  setStatus: (id: string, status: PostingStatus) =>
    api<{ posting: EmployerPosting }>(
      `/api/v1/employer/postings/${encodeURIComponent(id)}/status`,
      { method: "POST", body: { status } },
    ).then(posted),
  duplicate: (id: string) =>
    api<{ posting: EmployerPosting }>(
      `/api/v1/employer/postings/${encodeURIComponent(id)}/duplicate`,
      { method: "POST" },
    ).then(posted),
  /** About how many candidates the posting is aimed at: a count, never a person. */
  reach: (id: string) =>
    api<{ reach: { candidates: number | null; says: string } }>(
      `/api/v1/employer/postings/${encodeURIComponent(id)}/reach`,
    ).then((body) => body.reach.says),
  job: (id: string) =>
    api<{ job: PostedJob }>(`/api/v1/jobs/${encodeURIComponent(id)}`).then(
      (body) => body.job,
    ),
};

/** The stages an application moves through, in order, each with the word shown for it. */
export const STAGES = [
  ["prepared", "Prepared"],
  ["sent", "Applied"],
  ["replied", "They replied"],
  ["interview", "Interview"],
  ["offer", "Offer"],
  ["closed", "Closed"],
] as const;
export type Stage = (typeof STAGES)[number][0];

/** One application: the role, where it stands, and when each change was made. */
/** Something that waits on the person, with where to go for it (step 40). */
export type TodayItem = {
  kind: "cv_needed" | "approve" | "follow_up" | "look";
  text: string;
  href: string;
};

export const today = {
  get: () => api<{ items: TodayItem[] }>("/api/v1/today"),
};

/** One line of a CV written for a role, beside the lines of the person's own CV it rests on. */
export type PreparedLine = {
  heading: string;
  text: string;
  /** Worded differently from the person's own CV. */
  changed: boolean;
  /** The lines of the person's CV it rests on; none means it may not be approved. */
  from: string[];
};

/** A CV written for one of the person's matches (behind the feature `tailoring`). */
export type Prepared = {
  id: string;
  status: "queued" | "writing" | "ready" | "failed";
  problem: string | null;
  /** False once the person's answers or CV changed after it was asked for. */
  current: boolean;
  approved: boolean;
  /** `apply_at`: where the person applies, when a safe link is known. */
  role: { title: string; employer: string; apply_at: string | null };
  /** The person said they sent this CV (the apply kit). */
  sent: boolean;
  lines: PreparedLine[] | null;
};

const preparedPath = (job: string) =>
  `/api/v1/matches/${encodeURIComponent(job)}/prepared`;

export const prepared = {
  /** Asks for a CV for this match: the one there is, or a new one in the queue. */
  ask: (job: string) =>
    api<{ prepared: Prepared }>(
      `/api/v1/matches/${encodeURIComponent(job)}/prepare`,
      { method: "POST" },
    ),
  get: (job: string) => api<{ prepared: Prepared }>(preparedPath(job)),
  /** The person's own words for line `n`; refused unless their CV says it. */
  editLine: (job: string, n: number, text: string) =>
    api<{ prepared: Prepared }>(`${preparedPath(job)}/lines/${n}`, {
      method: "PUT",
      body: { text },
    }),
  /** The person says they sent the approved CV; oria records it and sends nothing. */
  sent: (job: string) =>
    api<{ prepared: Prepared }>(`${preparedPath(job)}/sent`, {
      method: "POST",
    }),
  approve: (job: string) =>
    api<{ prepared: Prepared }>(`${preparedPath(job)}/approve`, {
      method: "POST",
    }),
};

export type Application = {
  /** The role's id, as in the matches. */
  id: string;
  title: string;
  employer: string;
  stage: Stage;
  posting_open: boolean;
  history: { stage: Stage; at: string }[];
  /** The lines of the CV sent, when it was one oria prepared. */
  sent_cv: {
    sections: { heading: string; claims: { text: string }[] }[];
  } | null;
};

export const applications = {
  list: () => api<{ applications: Application[] }>("/api/v1/applications"),
  /** Says where the application for this role stands; answers the list as it now is. */
  setStage: (id: string, stage: Stage) =>
    api<{ applications: Application[] }>(
      `/api/v1/applications/${encodeURIComponent(id)}`,
      { method: "PUT", body: { stage } },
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

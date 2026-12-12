import {
  fireEvent,
  render as renderBare,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { ToastProvider } from "../components/Toast";
import { Employer } from "./Employer";
import { CompanyPeople } from "./CompanyPeople";
import { JobPage } from "./JobPage";
import { JoinCompany } from "./JoinCompany";
import { PostingEditor } from "./PostingEditor";

const render = (screen: ReactElement) =>
  renderBare(<ToastProvider>{screen}</ToastProvider>);

type Reply = { status: number; body?: unknown };
function server(replies: Record<string, (body: unknown) => Reply>) {
  const calls: { key: string; body: unknown }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (path: string, init: RequestInit) => {
      const key = `${init.method} ${path}`;
      const body = init.body ? JSON.parse(init.body as string) : undefined;
      calls.push({ key, body });
      const reply = replies[key]?.(body) ?? {
        status: 500,
        body: {
          error: {
            code: "internal",
            message: "Something went wrong on our side.",
          },
        },
      };
      return new Response(JSON.stringify(reply.body), { status: reply.status });
    }),
  );
  return calls;
}

const posting = (status: string, title: string, id: string) => ({
  id,
  title,
  status,
  views: status === "paused" ? 1 : 12,
  applications: 3,
  published_on: "2026-12-11",
  closes_on: status === "published" ? "2027-01-31" : null,
});

const company = {
  id: "c1",
  name: "Northwind Traders",
  website: "https://northwind.example",
  description: "We trade.",
  status: "verified",
  role: "admin",
  verified: true,
  postings: [
    posting("published", "Data Scientist", "p1"),
    posting("draft", "", "p2"),
    posting("paused", "Analyst", "p3"),
    posting("closed", "Intern", "p4"),
  ],
};

const details = {
  title: "Data Scientist",
  department: "Data",
  employment_type: "full_time",
  workplace: "hybrid",
  location: "Toronto, ON",
  vacancies: 2,
  overview: "You will build the churn models our retention team acts on.",
  responsibilities: ["Build and ship churn models"],
  required: ["Three years of Python"],
  preferred: [],
  skills: ["Python", "SQL"],
  min_years: 3,
  education: "A degree in a quantitative field",
  certifications: [],
  benefits: "Health and dental from day one.",
  pay_min: 110000,
  pay_max: 135000,
  currency: "CAD",
  existing_vacancy: true,
  uses_ai: false,
  industry: "",
  keywords: [],
  apply_by: "link",
  apply_to: "https://northwind.example/careers/ds",
  deadline: "2027-01-31",
  questions: ["Are you legally entitled to work in Canada?"],
  instructions: "Send a CV.",
  contact: "talent@northwind.example",
  audience: { roles: ["data-scientist"], levels: ["mid"], cities: [] },
};

const record = (over: object = {}) => ({
  posting: {
    id: "p1",
    company_id: "c1",
    status: "draft",
    details,
    views: 0,
    applications: 0,
    job_id: null,
    problems: [],
    cautions: [],
    ...over,
  },
});

const roles = () => ({
  status: 200,
  body: {
    families: [],
    roles: [
      { id: "data-scientist", label: "Data scientist", family: "data" },
      { id: "data-analyst", label: "Data analyst", family: "data" },
    ],
  },
});

afterEach(() => {
  vi.unstubAllGlobals();
  window.history.replaceState(null, "", "/");
});

it("asks for the company first, and says it will be checked", async () => {
  let made = false;
  const calls = server({
    "GET /api/v1/employer": () => ({ status: 200, body: { companies: [] } }),
    "POST /api/v1/employer/companies": () => {
      made = true;
      return {
        status: 201,
        body: {
          companies: [
            { ...company, status: "pending", verified: false, postings: [] },
          ],
        },
      };
    },
  });
  render(<Employer features={[]} />);
  const form = await screen.findByRole("form", { name: "Your company" });
  expect(form.textContent).toContain(
    "We check every company before its roles appear",
  );
  fireEvent.change(within(form).getByLabelText("Company name"), {
    target: { value: "Northwind Traders" },
  });
  fireEvent.change(within(form).getByLabelText("Website (https://)"), {
    target: { value: "https://northwind.example" },
  });
  fireEvent.change(within(form).getByLabelText("What the company does"), {
    target: { value: "We trade." },
  });
  fireEvent.click(within(form).getByRole("button", { name: "Continue" }));
  const section = await screen.findByRole("region", {
    name: "Northwind Traders",
  });
  expect(made).toBe(true);
  expect(calls.at(-1)?.body).toEqual({
    name: "Northwind Traders",
    website: "https://northwind.example",
    description: "We trade.",
  });
  // Pending: said plainly, with what can be done meanwhile.
  expect(within(section).getByRole("status").textContent).toContain(
    "We are checking this company",
  );
  expect(within(section).getByText("No roles yet.")).toBeTruthy();
  expect(
    within(section)
      .getByRole("link", { name: "Post a role" })
      .getAttribute("href"),
  ).toBe("/employer/new/c1");
});

it("lists a company's roles by state, with how each is doing and what can be done", async () => {
  const calls = server({
    "GET /api/v1/employer": () => ({
      status: 200,
      body: { companies: [company] },
    }),
    "GET /api/v1/employer/companies/c1/people": () => ({
      status: 200,
      body: { people: { members: [], invites: [] } },
    }),
    "POST /api/v1/employer/postings/p1/status": () => ({
      status: 200,
      body: record({ status: "paused" }),
    }),
    "POST /api/v1/employer/postings/p4/duplicate": () => ({
      status: 201,
      body: record({ id: "p9" }),
    }),
    "POST /api/v1/employer/postings/p3/status": () => ({
      status: 403,
      body: {
        error: {
          code: "company_unverified",
          message: "We check every company before its roles are shown.",
        },
      },
    }),
  });
  render(<Employer features={[]} />);
  const section = await screen.findByRole("region", {
    name: "Northwind Traders",
  });
  expect(within(section).queryByRole("status")).toBeNull();
  expect(
    within(section)
      .getAllByRole("heading", { level: 3 })
      .map((heading) => heading.textContent),
  ).toEqual(["Open (1)", "Drafts (1)", "Paused (1)", "Closed (1)", "People"]);
  const open = within(section).getByRole("list", { name: "Open roles" });
  expect(open.textContent).toContain(
    "12 views · 3 said they applied · last day 2027-01-31",
  );
  expect(
    within(open)
      .getByRole("link", { name: "Data Scientist" })
      .getAttribute("href"),
  ).toBe("/employer/postings/p1");
  // A draft with no title yet still has a name to open it by, and no figures.
  const drafts = within(section).getByRole("list", { name: "Drafts roles" });
  expect(
    within(drafts).getByRole("link", { name: "Untitled role" }),
  ).toBeTruthy();
  expect(drafts.textContent).not.toContain("views");
  // One view is "1 view".
  expect(
    within(section).getByRole("list", { name: "Paused roles" }).textContent,
  ).toContain("1 view · 3 said they applied");
  expect(
    within(section).getByRole("button", { name: "Resume: Analyst" }),
  ).toBeTruthy();
  expect(
    within(section).getByRole("button", { name: "Renew: Intern" }),
  ).toBeTruthy();

  fireEvent.click(
    within(open).getByRole("button", { name: "Pause: Data Scientist" }),
  );
  await waitFor(() =>
    expect(screen.getByRole("status").textContent).toContain(
      "Paused. It is off the board.",
    ),
  );
  expect(
    calls.find(
      (call) => call.key === "POST /api/v1/employer/postings/p1/status",
    )?.body,
  ).toEqual({ status: "paused" });

  // A move that is refused says why.
  fireEvent.click(
    within(section).getByRole("button", { name: "Resume: Analyst" }),
  );
  expect((await screen.findByRole("alert")).textContent).toContain(
    "We check every company",
  );

  // A copy opens as a new draft.
  fireEvent.click(
    within(section).getByRole("button", { name: "Duplicate: Intern" }),
  );
  await waitFor(() =>
    expect(window.location.pathname).toBe("/employer/postings/p9"),
  );
});

it("says so when the companies cannot be loaded, or one cannot be made", async () => {
  server({});
  render(<Employer features={[]} />);
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Something went wrong on our side.",
  );
  // The form is still offered; a refusal is shown on it.
  fireEvent.change(screen.getByLabelText("Company name"), {
    target: { value: "N" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toBe(
      "Something went wrong on our side.",
    ),
  );
  // A copy that fails says so too.
  vi.unstubAllGlobals();
  server({
    "GET /api/v1/employer": () => ({
      status: 200,
      body: { companies: [company] },
    }),
  });
  render(<Employer features={[]} />);
  fireEvent.click(
    await screen.findByRole("button", { name: "Duplicate: Intern" }),
  );
  await waitFor(() =>
    expect(screen.getAllByRole("alert").at(-1)?.textContent).toBe(
      "Something went wrong on our side.",
    ),
  );
});

it("writes a new role as a draft, says what it still needs, and publishes it when complete", async () => {
  window.history.replaceState(null, "", "/employer/new/c1");
  let kept = record({
    problems: [
      {
        field: "overview",
        message:
          "Describe the role in a few sentences (80 characters or more).",
      },
    ],
    cautions: [{ phrase: "young", why: "Age is a protected ground." }],
  });
  const calls = server({
    "GET /api/v1/reference/roles": roles,
    "POST /api/v1/employer/companies/c1/postings": () => ({
      status: 201,
      body: kept,
    }),
    "PUT /api/v1/employer/postings/p1": () => ({ status: 200, body: kept }),
    "GET /api/v1/employer/postings/p1/reach": () => ({
      status: 200,
      body: { reach: { candidates: 40, says: "About 40 candidates" } },
    }),
    "POST /api/v1/employer/postings/p1/status": () => ({
      status: 200,
      body: record({ status: "published" }),
    }),
  });
  render(<PostingEditor company="c1" features={[]} />);
  const form = await screen.findByRole("form", { name: "The role" });
  expect(
    screen.getByRole("heading", { level: 1, name: "A new role" }),
  ).toBeTruthy();
  const type = (label: string, value: string) =>
    fireEvent.change(within(form).getByLabelText(label), { target: { value } });
  type("Job title", "Data Scientist");
  type("Department", "Data");
  type("Employment type", "contract");
  type("Workplace", "remote");
  type("City and province", "Toronto, ON");
  type("Openings", "2");
  type("The role in a few sentences", "A young team.");
  type("What the person will do, one line each", "Build models\n\nShip them");
  type("What the role requires, one line each", "Python");
  type("Good to have, one line each", "dbt");
  type("Skills, one line each", "SQL");
  type("Years of experience, at least", "3");
  type("Education", "A degree");
  type("Certifications, one line each", "");
  type("Pay for a year, from", "$110,000");
  type("Pay for a year, to", "135000");
  type("Currency", "USD");
  type("Is this for a role open now?", "no");
  type("Do you use AI to screen, assess or select applicants?", "yes");
  type("Benefits", "Dental");
  type("Applications are taken", "email");
  type("Address to send applications to", "jobs@northwind.example");
  type("Last day to apply (year-month-day)", "2027-01-31");
  type(
    "Questions you will ask applicants, one line each",
    "Are you legally entitled to work in Canada?",
  );
  type("Instructions for applying", "Send a CV.");
  type("Contact for questions", "talent@northwind.example");
  // Aimed by the kind of role and the level: said in words that nothing else can be used.
  expect(form.textContent).toContain("Nothing else about a person can be used");
  fireEvent.click(await within(form).findByLabelText("Data scientist"));
  fireEvent.click(within(form).getByLabelText("Data analyst"));
  fireEvent.click(within(form).getByLabelText("Data analyst"));
  fireEvent.click(within(form).getByLabelText("Mid-level (2 to 7 years)"));

  fireEvent.click(within(form).getByRole("button", { name: "Save draft" }));
  await screen.findByRole("region", { name: "Before it can be published" });
  expect(
    calls.find(
      (call) => call.key === "POST /api/v1/employer/companies/c1/postings",
    )?.body,
  ).toMatchObject({
    title: "Data Scientist",
    employment_type: "contract",
    workplace: "remote",
    vacancies: 2,
    responsibilities: ["Build models", "Ship them"],
    min_years: 3,
    pay_min: 110000,
    pay_max: 135000,
    currency: "USD",
    existing_vacancy: false,
    uses_ai: true,
    apply_by: "email",
    apply_to: "jobs@northwind.example",
    deadline: "2027-01-31",
    certifications: [],
    audience: { roles: ["data-scientist"], levels: ["mid"], cities: [] },
  });
  expect(screen.getByText("Draft saved.")).toBeTruthy();
  expect(window.location.pathname).toBe("/employer/postings/p1");
  expect(
    screen.getByRole("region", { name: "Before it can be published" })
      .textContent,
  ).toContain("Describe the role in a few sentences");
  expect(
    screen.getByRole("region", { name: "Wording to think again about" })
      .textContent,
  ).toContain('"young": Age is a protected ground.');
  await screen.findByText(
    /About 40 candidates have said this is the kind of work/,
  );

  // Not complete: publishing says so and asks the server for nothing more.
  fireEvent.click(screen.getByRole("button", { name: "Publish" }));
  expect((await screen.findByRole("alert")).textContent).toContain(
    "not complete yet",
  );
  expect(calls.some((call) => call.key.endsWith("/status"))).toBe(false);

  // Complete: it is published and the person is back with their roles.
  kept = record();
  fireEvent.click(screen.getByRole("button", { name: "Publish" }));
  await waitFor(() => expect(window.location.pathname).toBe("/employer"));
  expect(calls.at(-1)).toEqual({
    key: "POST /api/v1/employer/postings/p1/status",
    body: { status: "published" },
  });
});

it("opens a published role to edit, previews it as candidates see it, pauses and closes it", async () => {
  const calls = server({
    "GET /api/v1/reference/roles": roles,
    "GET /api/v1/employer/postings/p1": () => ({
      status: 200,
      body: record({ status: "published" }),
    }),
    "PUT /api/v1/employer/postings/p1": () => ({
      status: 200,
      body: record({ status: "published" }),
    }),
    "POST /api/v1/employer/postings/p1/status": (body) => ({
      status: 200,
      body: record({ status: (body as { status: string }).status }),
    }),
  });
  const first = render(<PostingEditor id="p1" features={[]} />);
  const form = await screen.findByRole("form", { name: "The role" });
  expect(
    (within(form).getByLabelText("Job title") as HTMLInputElement).value,
  ).toBe("Data Scientist");
  expect(
    (
      within(form).getByLabelText(
        "Link to apply (https://)",
      ) as HTMLInputElement
    ).value,
  ).toBe("https://northwind.example/careers/ds");
  // Published: there is no "Publish", and saving says candidates see the change.
  expect(within(form).queryByRole("button", { name: "Publish" })).toBeNull();
  fireEvent.change(
    within(form).getByLabelText("Last day to apply (year-month-day)"),
    { target: { value: " " } },
  );
  fireEvent.change(
    within(form).getByLabelText("Years of experience, at least"),
    { target: { value: "" } },
  );
  fireEvent.click(within(form).getByRole("button", { name: "Save" }));
  await screen.findByText("Saved. Candidates see the change now.");
  expect(
    calls.find((call) => call.key === "PUT /api/v1/employer/postings/p1")?.body,
  ).toMatchObject({ deadline: null, min_years: null });

  // The preview is the candidate's page, and leads back.
  fireEvent.click(screen.getByRole("button", { name: "Preview" }));
  expect(
    screen.getByText("This is the page candidates will see."),
  ).toBeTruthy();
  expect(
    screen.getByRole("heading", { level: 1, name: "Data Scientist" }),
  ).toBeTruthy();
  expect(
    screen
      .getByRole("link", { name: "Apply on the employer's site" })
      .getAttribute("href"),
  ).toBe("https://northwind.example/careers/ds");
  fireEvent.click(screen.getByRole("button", { name: "Back to editing" }));

  fireEvent.click(await screen.findByRole("button", { name: "Pause" }));
  await waitFor(() => expect(window.location.pathname).toBe("/employer"));
  expect(calls.at(-1)?.body).toEqual({ status: "paused" });
  first.unmount();

  window.history.replaceState(null, "", "/employer/postings/p1");
  render(<PostingEditor id="p1" features={[]} />);
  fireEvent.click(await screen.findByRole("button", { name: "Close" }));
  await waitFor(() => expect(window.location.pathname).toBe("/employer"));
  expect(calls.at(-1)?.body).toEqual({ status: "closed" });
});

it("says why a role cannot be opened, saved or published", async () => {
  server({ "GET /api/v1/reference/roles": roles });
  const first = render(<PostingEditor id="p1" features={[]} />);
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Something went wrong on our side.",
  );
  expect(
    screen
      .getByRole("link", { name: "Back to your roles" })
      .getAttribute("href"),
  ).toBe("/employer");
  first.unmount();

  server({
    "GET /api/v1/reference/roles": roles,
    "GET /api/v1/employer/postings/p1": () => ({
      status: 200,
      body: record({ status: "closed" }),
    }),
    "PUT /api/v1/employer/postings/p1": () => ({
      status: 200,
      body: record({ status: "closed" }),
    }),
    "POST /api/v1/employer/postings/p1/status": () => ({
      status: 403,
      body: {
        error: {
          code: "company_unverified",
          message: "Yours is being checked: you can keep writing drafts.",
        },
      },
    }),
  });
  const second = render(<PostingEditor id="p1" features={[]} />);
  // A closed role is renewed rather than published.
  fireEvent.click(await screen.findByRole("button", { name: "Renew" }));
  expect((await screen.findByRole("alert")).textContent).toContain(
    "Yours is being checked",
  );
  second.unmount();

  server({
    "GET /api/v1/reference/roles": roles,
    "POST /api/v1/employer/companies/c1/postings": () => ({
      status: 422,
      body: {
        error: {
          code: "too_long",
          message: "title: This is longer than 120 characters.",
        },
      },
    }),
  });
  render(<PostingEditor company="c1" features={[]} />);
  fireEvent.click(await screen.findByRole("button", { name: "Save draft" }));
  expect((await screen.findByRole("alert")).textContent).toContain(
    "longer than 120 characters",
  );
});

it("shows a posted role to a candidate: who posted it, the facts, how to apply", async () => {
  server({
    "GET /api/v1/jobs/j1": () => ({
      status: 200,
      body: {
        job: {
          status: "published",
          details: {
            ...details,
            apply_by: "email",
            apply_to: "jobs@northwind.example",
            preferred: ["dbt"],
          },
          published_on: "2026-12-11",
          company: {
            name: "Northwind Traders",
            description: "We trade.",
            website: "https://northwind.example",
            verified: true,
          },
        },
      },
    }),
  });
  render(<JobPage id="j1" features={[]} />);
  await screen.findByRole("heading", { level: 1, name: "Data Scientist" });
  const page = screen.getByRole("article");
  // The source is always said.
  expect(page.textContent).toContain("Posted on oria by Northwind Traders");
  expect(page.textContent).not.toContain("not been verified");
  expect(page.textContent).toContain(
    "Full-time · Hybrid · Toronto, ON · $110,000 to $135,000 CAD a year · 3 or more years · 2 openings",
  );
  expect(
    within(page)
      .getAllByRole("heading", { level: 2 })
      .map((heading) => heading.textContent),
  ).toEqual([
    "What you will do",
    "What the role requires",
    "Good to have",
    "Skills",
    "Education and certifications",
    "Pay and benefits",
    "How to apply",
    "They will ask you",
    "About Northwind Traders",
  ]);
  expect(
    within(page)
      .getByRole("link", { name: "Email your application" })
      .getAttribute("href"),
  ).toBe("mailto:jobs@northwind.example");
  expect(page.textContent).toContain("Apply by 2027-01-31.");
  expect(page.textContent).toContain("Questions: talent@northwind.example");
  expect(
    within(page)
      .getByRole("link", { name: "northwind.example" })
      .getAttribute("href"),
  ).toBe("https://northwind.example");
});

it("says when a role is no longer open, or cannot be loaded, and words pay by what is known", async () => {
  server({
    "GET /api/v1/jobs/j1": () => ({
      status: 404,
      body: { error: { code: "not_found", message: "No." } },
    }),
  });
  const first = render(<JobPage id="j1" features={[]} />);
  await screen.findByRole("heading", { name: "This role is no longer open" });
  fireEvent.click(screen.getByRole("button", { name: "See your matches" }));
  first.unmount();

  server({});
  const second = render(<JobPage id="j1" features={[]} />);
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Something went wrong on our side.",
  );
  second.unmount();

  const job = (over: object) => ({
    status: 200,
    body: {
      job: {
        status: "draft",
        details: {
          ...details,
          min_years: null,
          vacancies: 1,
          questions: [],
          instructions: "",
          contact: "",
          deadline: null,
          apply_to: "",
          ...over,
        },
        published_on: null,
        company: {
          name: "Northwind Traders",
          description: null,
          website: null,
          verified: false,
        },
      },
    },
  });
  server({ "GET /api/v1/jobs/j1": () => job({ pay_min: null }) });
  const third = render(<JobPage id="j1" features={[]} />);
  const page = await screen.findByRole("article");
  expect(page.textContent).toContain("This company has not been verified yet");
  expect(page.textContent).toContain("up to $135,000 CAD a year");
  expect(within(page).queryByRole("link")).toBeNull();
  expect(page.textContent).not.toContain("About Northwind Traders");
  third.unmount();

  server({ "GET /api/v1/jobs/j1": () => job({ pay_max: null }) });
  const fourth = render(<JobPage id="j1" features={[]} />);
  expect((await screen.findByRole("article")).textContent).toContain(
    "from $110,000 CAD a year",
  );
  fourth.unmount();
  server({
    "GET /api/v1/jobs/j1": () => job({ pay_max: null, pay_min: null }),
  });
  render(<JobPage id="j1" features={[]} />);
  expect((await screen.findByRole("article")).textContent).not.toContain(
    "a year",
  );
});

it("links a company recorded by its domain alone to its site over https", async () => {
  server({
    "GET /api/v1/jobs/j1": () => ({
      status: 200,
      body: {
        job: {
          status: "published",
          details,
          published_on: "2026-12-11",
          company: {
            name: "Northwind Traders",
            description: null,
            website: "northwind.example",
            verified: true,
          },
        },
      },
    }),
  });
  render(<JobPage id="j1" features={[]} />);
  const link = await screen.findByRole("link", { name: "northwind.example" });
  expect(link.getAttribute("href")).toBe("https://northwind.example");
});

it("tells candidates whether a role is open now and whether the employer screens with AI", async () => {
  const page = (over: object) => ({
    status: 200,
    body: {
      job: {
        status: "published",
        details: { ...details, ...over },
        published_on: "2026-12-12",
        company: {
          name: "Northwind Traders",
          description: null,
          website: null,
          verified: true,
        },
      },
    },
  });
  server({ "GET /api/v1/jobs/j1": () => page({}) });
  const first = render(<JobPage id="j1" features={[]} />);
  let text = (await screen.findByRole("article")).textContent;
  expect(text).toContain("This posting is for a role open now.");
  expect(text).toContain(
    "Northwind Traders does not use AI to screen, assess or select applicants.",
  );
  first.unmount();

  server({
    "GET /api/v1/jobs/j1": () =>
      page({ existing_vacancy: false, uses_ai: true }),
  });
  const second = render(<JobPage id="j1" features={[]} />);
  text = (await screen.findByRole("article")).textContent;
  expect(text).toContain("No role is open now");
  expect(text).toContain(
    "Northwind Traders uses AI to screen, assess or select applicants.",
  );
  second.unmount();

  // A posting saved before the two questions existed says neither.
  server({
    "GET /api/v1/jobs/j1": () =>
      page({ existing_vacancy: null, uses_ai: null }),
  });
  render(<JobPage id="j1" features={[]} />);
  text = (await screen.findByRole("article")).textContent;
  expect(text).not.toContain("role open now");
  expect(text).not.toContain("AI to screen");
});

it("lets a candidate report a published role, and says nothing is told to the employer", async () => {
  const calls = server({
    "GET /api/v1/jobs/j1": () => ({
      status: 200,
      body: {
        job: {
          status: "published",
          details,
          published_on: "2026-12-12",
          company: {
            name: "Northwind Traders",
            description: null,
            website: null,
            verified: true,
          },
        },
      },
    }),
    "POST /api/v1/jobs/j1/report": () => ({
      status: 201,
      body: { reported: true },
    }),
  });
  render(<JobPage id="j1" features={[]} />);
  fireEvent.click(
    await screen.findByRole("button", { name: "Report this posting" }),
  );
  const send = await screen.findByRole("button", { name: "Send report" });
  // A reason first: the server takes nothing else.
  expect((send as HTMLButtonElement).disabled).toBe(true);
  fireEvent.click(
    screen.getByRole("radio", {
      name: "It looks like a scam, or asks for money",
    }),
  );
  fireEvent.change(
    screen.getByLabelText("Anything we should know (optional)"),
    {
      target: { value: "Asks for a fee." },
    },
  );
  fireEvent.click(send);
  await screen.findByText(/The employer is not told who sent it\./);
  expect(calls.find((call) => call.key.endsWith("/report"))?.body).toEqual({
    reason: "scam",
    details: "Asks for a fee.",
  });
});

it("offers no report on an employer's own draft", async () => {
  server({
    "GET /api/v1/jobs/j1": () => ({
      status: 200,
      body: {
        job: {
          status: "draft",
          details,
          published_on: null,
          company: {
            name: "Northwind Traders",
            description: null,
            website: null,
            verified: true,
          },
        },
      },
    }),
  });
  render(<JobPage id="j1" features={[]} />);
  await screen.findByRole("article");
  expect(
    screen.queryByRole("button", { name: "Report this posting" }),
  ).toBeNull();
});

it("lets an admin make an invitation link shown once, and withdraw it", async () => {
  const people = {
    members: [
      { email: "ada@northwind.example", role: "admin", status: "verified" },
    ],
    invites: [] as { id: string; role: string; expires_on: string }[],
  };
  const calls = server({
    "GET /api/v1/employer/companies/c1/people": () => ({
      status: 200,
      body: { people },
    }),
    "POST /api/v1/employer/companies/c1/invites": () => {
      people.invites = [{ id: "i1", role: "admin", expires_on: "2026-12-19" }];
      return {
        status: 201,
        body: {
          invite: {
            id: "i1",
            role: "admin",
            expires_on: "2026-12-19",
            token: "a".repeat(64),
          },
        },
      };
    },
    "DELETE /api/v1/employer/invites/i1": () => {
      people.invites = [];
      return { status: 204 };
    },
  });
  render(<CompanyPeople company="c1" admin />);
  await screen.findByText("ada@northwind.example · Admin");
  fireEvent.change(screen.getByLabelText("Invite a colleague as"), {
    target: { value: "admin" },
  });
  fireEvent.click(
    screen.getByRole("button", { name: "Make an invitation link" }),
  );
  const link = (await screen.findByLabelText(
    /Send this link to your colleague/,
  )) as HTMLInputElement;
  expect(link.value).toBe(
    `${window.location.origin}/employer/join/${"a".repeat(64)}`,
  );
  expect(calls.find((call) => call.key.endsWith("/invites"))?.body).toEqual({
    role: "admin",
  });
  fireEvent.click(
    await screen.findByRole("button", {
      name: "Withdraw the admin invitation open until 2026-12-19",
    }),
  );
  await waitFor(() =>
    expect(screen.queryByLabelText(/Send this link/)).toBeNull(),
  );
  expect(screen.queryByRole("list", { name: "Open invitations" })).toBeNull();
});

it("shows a recruiter the people but no way to invite", async () => {
  server({
    "GET /api/v1/employer/companies/c1/people": () => ({
      status: 200,
      body: {
        people: {
          members: [
            {
              email: "ada@northwind.example",
              role: "admin",
              status: "verified",
            },
            {
              email: "bob@northwind.example",
              role: "recruiter",
              status: "verified",
            },
          ],
          invites: [],
        },
      },
    }),
  });
  render(<CompanyPeople company="c1" admin={false} />);
  await screen.findByText("bob@northwind.example · Recruiter");
  expect(screen.queryByLabelText("Invite a colleague as")).toBeNull();
});

it("joins a company by a colleague's link, and says when a link does not work", async () => {
  const calls = server({
    "GET /api/v1/employer/join/t1": () => ({
      status: 200,
      body: { invite: { company: "Northwind Traders", role: "recruiter" } },
    }),
    "POST /api/v1/employer/join/t1": () => ({
      status: 200,
      body: { companies: [] },
    }),
  });
  const first = render(<JoinCompany token="t1" features={[]} />);
  expect(
    (await screen.findByText(/A colleague invited you/)).textContent,
  ).toContain("Northwind Traders as a recruiter");
  fireEvent.click(
    screen.getByRole("button", { name: "Join Northwind Traders" }),
  );
  await waitFor(() => expect(window.location.pathname).toBe("/employer"));
  expect(calls.map((call) => call.key)).toContain(
    "POST /api/v1/employer/join/t1",
  );
  first.unmount();

  server({
    "GET /api/v1/employer/join/t2": () => ({
      status: 404,
      body: { error: { code: "not_found", message: "Not found." } },
    }),
  });
  render(<JoinCompany token="t2" features={[]} />);
  await screen.findByText("This invitation does not work");
});

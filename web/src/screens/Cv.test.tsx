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
import { Cv } from "./Cv";
import css from "./Cv.css?raw";

const render = (screen: ReactElement) =>
  renderBare(<ToastProvider>{screen}</ToastProvider>);

const cv = {
  format: "classic",
  contact: {
    name: "",
    email: "ada@example.ca",
    phone: "",
    location: "",
    link: "",
  },
  content: {
    summary: "Analyst who builds revenue reporting.",
    experience: [
      {
        employer: "Shopify",
        title: "Data Analyst",
        start: "2022",
        end: "present",
        lines: ["Built weekly revenue dashboards"],
      },
    ],
    education: [
      {
        institution: "University of Waterloo",
        credential: "BMath",
        year: "2020",
      },
    ],
    skills: ["SQL", "Python"],
    projects: [{ name: "Transit explorer", lines: ["Open data on delays"] }],
  },
  edited: false,
};

function server(
  replies: Record<
    string,
    (body: unknown) => { status: number; body?: unknown }
  >,
) {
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

/** A server that keeps what is sent, as the real one does. */
function keeping(start = cv) {
  let now = start;
  return server({
    "GET /api/v1/cv": () => ({ status: 200, body: { cv: now } }),
    "PUT /api/v1/cv": (body) => {
      const change = body as Partial<typeof cv> & { content?: unknown };
      now = {
        ...now,
        ...change,
        content:
          change.content === null
            ? cv.content
            : (change.content ?? now.content),
        edited:
          change.content === undefined ? now.edited : change.content !== null,
      } as typeof cv;
      return { status: 200, body: { cv: now } };
    },
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
  window.history.replaceState(null, "", "/");
});

it("shows the person's own CV in all eight formats and the chosen one large", async () => {
  const calls = keeping();
  render(<Cv features={[]} />);
  await screen.findByRole("heading", { name: "Choose a format" });
  const names = screen
    .getAllByRole("button", { pressed: false })
    .concat(screen.getAllByRole("button", { pressed: true }))
    .map((button) => button.textContent);
  expect(names.sort()).toEqual([
    "Classic",
    "Editorial",
    "Executive",
    "Minimal",
    "Modern",
    "Plain",
    "Sidebar",
    "Technical",
  ]);
  // Each small page is their CV, drawn, and is a picture: nothing in it can be reached.
  const thumbs = document.querySelectorAll(".cv-thumb");
  expect(thumbs).toHaveLength(8);
  for (const thumb of thumbs) {
    expect(thumb.getAttribute("aria-hidden")).toBe("true");
    expect(thumb.hasAttribute("inert")).toBe(true);
    expect(thumb.textContent).toContain("Built weekly revenue dashboards");
  }
  expect(
    screen
      .getByRole("button", { name: "Classic" })
      .getAttribute("aria-pressed"),
  ).toBe("true");
  // The chosen one, large, is the real page; a missing name is asked for.
  const page = screen.getByRole("article", { name: "Your CV, Classic format" });
  expect(page.closest(".cv-preview")).toBeTruthy();
  expect(
    screen.getByText(/Your name and phone number are not kept/),
  ).toBeTruthy();

  // Choosing another keeps the choice and shows it.
  fireEvent.click(screen.getByRole("button", { name: "Sidebar" }));
  await screen.findByRole("article", { name: "Your CV, Sidebar format" });
  expect(calls.at(-1)).toEqual({
    key: "PUT /api/v1/cv",
    body: { format: "sidebar" },
  });
  expect(
    screen.getByRole("heading", { level: 2, name: "Sidebar" }),
  ).toBeTruthy();
  // A format in columns says whom it is best sent to.
  expect(screen.getByText(/best sent to a person/)).toBeTruthy();
});

it("prints the chosen format as the PDF", async () => {
  keeping();
  const print = vi.fn();
  vi.stubGlobal("print", print);
  render(<Cv features={[]} />);
  fireEvent.click(await screen.findByRole("button", { name: "Download PDF" }));
  expect(print).toHaveBeenCalledOnce();
  // On paper: the sheet alone, without its screen padding, on a white page.
  const printing = css.slice(css.indexOf("@media print {"));
  expect(printing).toContain(".cv-chosen > :not(.cv-preview)");
  expect(printing).toMatch(
    /\.cv-preview \.cv-page \{\s*aspect-ratio: auto;\s*padding: 0;/,
  );
  expect(printing).toContain("background: var(--color-paper);");
});

it("edits the words and the details, and every format follows", async () => {
  const calls = keeping();
  render(<Cv features={[]} />);
  fireEvent.click(await screen.findByRole("button", { name: "Edit" }));
  const form = screen.getByRole("form", { name: "Edit your CV" });
  fireEvent.change(within(form).getByLabelText("Name"), {
    target: { value: "Ada Lovelace" },
  });
  fireEvent.change(within(form).getByLabelText("Phone"), {
    target: { value: "416 555 0100" },
  });
  fireEvent.change(within(form).getByLabelText("City"), {
    target: { value: "Toronto, ON" },
  });
  fireEvent.change(within(form).getByLabelText("Link (a site or a profile)"), {
    target: { value: "ada.example" },
  });
  fireEvent.change(within(form).getByLabelText("Email"), {
    target: { value: "ada@lovelace.example" },
  });
  fireEvent.change(within(form).getByLabelText("A few sentences about you"), {
    target: { value: " Analyst. " },
  });
  const role = within(form).getByRole("group", { name: "Role 1" });
  fireEvent.change(within(role).getByLabelText("Title"), {
    target: { value: "Senior Data Analyst" },
  });
  fireEvent.change(within(role).getByLabelText("Employer"), {
    target: { value: "Shopify Inc." },
  });
  fireEvent.change(
    within(role).getByLabelText("From (year, or year and month)"),
    { target: { value: "2021" } },
  );
  fireEvent.change(within(role).getByLabelText("To (or: present)"), {
    target: { value: "" },
  });
  fireEvent.change(within(role).getByLabelText("What you did, one line each"), {
    target: {
      value: "Built weekly revenue dashboards\n\n  Mentored two analysts  ",
    },
  });
  const school = within(form).getByRole("group", { name: "Education 1" });
  fireEvent.change(within(school).getByLabelText("Degree or certificate"), {
    target: { value: "BMath, Statistics" },
  });
  fireEvent.change(within(school).getByLabelText("School"), {
    target: { value: "Waterloo" },
  });
  fireEvent.change(within(school).getByLabelText("Year"), {
    target: { value: "" },
  });
  fireEvent.change(within(form).getByLabelText("One on each line"), {
    target: { value: "SQL\nPython\n\ndbt" },
  });
  const project = within(form).getByRole("group", { name: "Project 1" });
  fireEvent.change(within(project).getByLabelText("Project name"), {
    target: { value: "Transit delay explorer" },
  });
  fireEvent.change(
    within(project).getByLabelText("What it was, one line each"),
    { target: { value: "Open data" } },
  );
  // An entry added and left empty is not kept; one added and filled in is.
  fireEvent.click(within(form).getByRole("button", { name: "Add a role" }));
  fireEvent.click(within(form).getByRole("button", { name: "Add education" }));
  fireEvent.change(
    within(
      within(form).getByRole("group", { name: "Education 2" }),
    ).getByLabelText("School"),
    { target: { value: "Seneca College" } },
  );
  fireEvent.click(within(form).getByRole("button", { name: "Add a project" }));
  fireEvent.click(within(form).getByRole("button", { name: "Save" }));

  await screen.findByRole("heading", { name: "Choose a format" });
  expect(calls.at(-1)).toEqual({
    key: "PUT /api/v1/cv",
    body: {
      contact: {
        name: "Ada Lovelace",
        email: "ada@lovelace.example",
        phone: "416 555 0100",
        location: "Toronto, ON",
        link: "ada.example",
      },
      content: {
        summary: "Analyst.",
        experience: [
          {
            employer: "Shopify Inc.",
            title: "Senior Data Analyst",
            start: "2021",
            end: null,
            lines: ["Built weekly revenue dashboards", "Mentored two analysts"],
          },
        ],
        education: [
          {
            institution: "Waterloo",
            credential: "BMath, Statistics",
            year: null,
          },
          { institution: "Seneca College", credential: null, year: null },
        ],
        skills: ["SQL", "Python", "dbt"],
        projects: [{ name: "Transit delay explorer", lines: ["Open data"] }],
      },
    },
  });
  expect(screen.getByRole("status").textContent).toContain(
    "Saved. Every format shows the change.",
  );
  for (const thumb of document.querySelectorAll(".cv-thumb"))
    expect(thumb.textContent).toContain("Mentored two analysts");

  // Edited: the way back to the CV as it was read is offered, and taken.
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  fireEvent.click(
    screen.getByRole("button", { name: "Go back to my CV as it was read" }),
  );
  await screen.findByRole("heading", { name: "Choose a format" });
  expect(calls.at(-1)).toEqual({
    key: "PUT /api/v1/cv",
    body: { content: null },
  });
});

it("keeps the content as it was read when only the details change, and can remove an entry", async () => {
  const calls = keeping();
  render(<Cv features={[]} />);
  fireEvent.click(await screen.findByRole("button", { name: "Edit" }));
  // Not edited yet: there is nothing to go back to.
  expect(
    screen.queryByRole("button", { name: "Go back to my CV as it was read" }),
  ).toBeNull();
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Ada" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await screen.findByRole("heading", { name: "Choose a format" });
  expect(calls.at(-1)?.body).toEqual({
    contact: { ...cv.contact, name: "Ada" },
  });

  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove this role" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove this entry" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove this project" }));
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await screen.findByRole("heading", { name: "Choose a format" });
  const sent = calls.at(-1)?.body as { content: typeof cv.content };
  expect(sent.content.experience).toEqual([]);
  expect(sent.content.education).toEqual([]);
  expect(sent.content.projects).toEqual([]);

  // Cancel leaves everything as it was.
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  fireEvent.change(screen.getByLabelText("Name"), {
    target: { value: "Someone else" },
  });
  const before = calls.length;
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  await screen.findByRole("heading", { name: "Choose a format" });
  expect(calls).toHaveLength(before);
});

it("says what to do before a CV has been read, and when something fails", async () => {
  server({
    "GET /api/v1/cv": () => ({
      status: 409,
      body: { error: { code: "cv_needed", message: "Add your CV first." } },
    }),
  });
  const first = render(<Cv features={[]} />);
  await screen.findByRole("heading", {
    name: "Add your CV to see it in eight formats",
  });
  fireEvent.click(screen.getByRole("button", { name: "Add your CV" }));
  await waitFor(() =>
    expect(window.location.pathname).toBe("/settings/answers/10"),
  );
  first.unmount();

  // The CV cannot be loaded: the reason, and no empty gallery.
  server({});
  const second = render(<Cv features={[]} />);
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Something went wrong on our side.",
  );
  expect(screen.queryByRole("heading", { name: "Choose a format" })).toBeNull();
  second.unmount();

  // A choice that cannot be kept says so and stays where it was; so does an edit.
  server({
    "GET /api/v1/cv": () => ({ status: 200, body: { cv } }),
    "PUT /api/v1/cv": () => ({
      status: 422,
      body: {
        error: { code: "invalid_cv", message: "Part of it is too long." },
      },
    }),
  });
  render(<Cv features={[]} />);
  fireEvent.click(await screen.findByRole("button", { name: "Modern" }));
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Part of it is too long.",
  );
  expect(
    screen
      .getByRole("button", { name: "Classic" })
      .getAttribute("aria-pressed"),
  ).toBe("true");
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Part of it is too long.",
  );
  expect(screen.getByRole("form", { name: "Edit your CV" })).toBeTruthy();
});

it("lays the gallery two to a row on a phone and four from a tablet", () => {
  expect(css).toMatch(
    /\.cv-gallery \{\s*display: grid;\s*grid-template-columns: repeat\(2, minmax\(0, 1fr\)\);/,
  );
  expect(css).toMatch(
    /@media \(min-width: 768px\) \{\s*\.cv-gallery \{\s*grid-template-columns: repeat\(4, minmax\(0, 1fr\)\);/,
  );
  // The whole card answers to its name's button, which is a full target.
  expect(css).toMatch(
    /\.cv-choice-name::after \{\s*content: "";\s*position: absolute;\s*inset: 0;/,
  );
  expect(css).toMatch(/\.cv-choice-name \{[^}]*min-height: var\(--target\);/);
});

it("says a CV that was added is waiting to be read, and looks again when asked", async () => {
  let read = false;
  server({
    "GET /api/v1/cv": () =>
      read
        ? { status: 200, body: { cv } }
        : {
            status: 409,
            body: {
              error: {
                code: "cv_waiting",
                message: "Your CV is waiting to be read.",
              },
            },
          },
  });
  render(<Cv features={[]} />);
  await screen.findByRole("heading", { name: "Your CV is waiting to be read" });
  // Not the person's to fix: no "Add your CV" here.
  expect(screen.queryByRole("button", { name: "Add your CV" })).toBeNull();
  read = true;
  fireEvent.click(screen.getByRole("button", { name: "Look again" }));
  await screen.findByRole("heading", { name: "Choose a format" });
});

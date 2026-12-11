import { render } from "@testing-library/react";
import { expect, it } from "vitest";
import type { CvContact, CvContent } from "../api";
import { CvSheet, period } from "./CvSheet";
import { FORMATS, format } from "./formats";
import css from "./CvSheet.css?raw";

const contact: CvContact = {
  name: "Ada Lovelace",
  email: "ada@example.ca",
  phone: "416 555 0100",
  location: "Toronto, ON",
  link: "",
};

const content: CvContent = {
  summary: "Analyst who builds revenue reporting.",
  experience: [
    {
      employer: "Shopify",
      title: "Data Analyst",
      start: "2022-03",
      end: "present",
      lines: ["Built weekly revenue dashboards in SQL and Python"],
    },
  ],
  education: [
    {
      institution: "University of Waterloo",
      credential: "BMath",
      year: "2020",
    },
    { institution: "Seneca College", credential: null, year: null },
  ],
  skills: ["SQL", "Python"],
  projects: [{ name: "Transit explorer", lines: ["Open data on delays"] }],
};

const FACTS = [
  "Ada Lovelace",
  "ada@example.ca",
  "416 555 0100",
  "Toronto, ON",
  "Analyst who builds revenue reporting.",
  "Data Analyst",
  "Shopify",
  "Mar 2022 – Present",
  "Built weekly revenue dashboards in SQL and Python",
  "BMath",
  "University of Waterloo",
  "2020",
  "Seneca College",
  "SQL",
  "Python",
  "Transit explorer",
  "Open data on delays",
];

it("offers eight formats, each with a name and a line on whom it suits", () => {
  expect(FORMATS.map((one) => one.key)).toEqual([
    "classic",
    "modern",
    "minimal",
    "executive",
    "editorial",
    "technical",
    "sidebar",
    "plain",
  ]);
  for (const one of FORMATS) {
    expect(one.name.length).toBeGreaterThan(3);
    expect(one.note.length).toBeGreaterThan(30);
  }
  // An unknown key falls back to the first rather than drawing nothing.
  expect(format("comic").key).toBe("classic");
});

it.each(FORMATS.map((one) => one.key))(
  "%s says everything the CV says and nothing else",
  (key) => {
    const { container } = render(
      <CvSheet content={content} contact={contact} format={key} />,
    );
    const page = container.querySelector(`.cv-body.cv-${key}`);
    const text = page?.textContent ?? "";
    for (const fact of FACTS) expect(text).toContain(fact);
    // Every word on the page is a fact of the CV, a heading or the contact label.
    const headings = [...(page?.querySelectorAll(".cv-heading") ?? [])].map(
      (heading) => heading.textContent ?? "",
    );
    let rest = text;
    for (const known of [...FACTS, ...headings].sort(
      (a, b) => b.length - a.length,
    ))
      rest = rest.split(known).join("");
    expect(rest.trim()).toBe("");
    expect(page?.getAttribute("aria-label")).toBe(
      `Your CV, ${format(key).name} format`,
    );
  },
);

it("differs between formats in structure: the order of the parts, and a second column", () => {
  const order = (key: string) => {
    const { container, unmount } = render(
      <CvSheet content={content} contact={contact} format={key} />,
    );
    const found = [...container.querySelectorAll(".cv-heading")].map(
      (heading) => heading.textContent,
    );
    unmount();
    return found;
  };
  expect(order("classic")).toEqual([
    "Profile",
    "Experience",
    "Education",
    "Skills",
    "Projects",
  ]);
  // Skills and projects lead where the work is technical; strengths, for a senior role.
  expect(order("technical")).toEqual([
    "Summary",
    "Skills",
    "Projects",
    "Experience",
    "Education",
  ]);
  expect(order("executive").slice(0, 3)).toEqual([
    "Profile",
    "Core strengths",
    "Career",
  ]);
  // The sidebar is written after the experience, so the page reads name first.
  expect(order("sidebar")).toEqual([
    "Profile",
    "Experience",
    "Projects",
    "Contact",
    "Skills",
    "Education",
  ]);
  const { container } = render(
    <CvSheet content={content} contact={contact} format="sidebar" />,
  );
  const aside = container.querySelector(".cv-aside");
  expect(aside?.textContent).toContain("ada@example.ca");
  expect(container.querySelector(".cv-main .cv-name")?.textContent).toBe(
    "Ada Lovelace",
  );
  expect(css).toMatch(/\.cv-sidebar \.cv-aside \{\s*order: -1;/);
});

it("leaves out a part the CV has nothing for, and asks for a name that is missing", () => {
  const { container } = render(
    <CvSheet
      content={{
        summary: null,
        experience: [],
        education: [],
        skills: ["SQL"],
        projects: [],
      }}
      contact={{ ...contact, name: "", phone: "", location: "" }}
      format="modern"
    />,
  );
  expect(
    [...container.querySelectorAll(".cv-heading")].map(
      (heading) => heading.textContent,
    ),
  ).toEqual(["Skills"]);
  expect(container.querySelector(".cv-name")?.textContent).toBe("Your name");
  expect(container.querySelectorAll(".cv-contact span")).toHaveLength(1);
});

it("writes a role's time as a CV does", () => {
  expect(period("2022-03", "present")).toBe("Mar 2022 – Present");
  expect(period("2019", "2021-12")).toBe("2019 – Dec 2021");
  expect(period("2020", null)).toBe("2020");
  expect(period(undefined, undefined)).toBe("");
  // A date nobody could read as a month is left as written.
  expect(period("2020-13", "spring")).toBe("2020-13 – spring");
});

it("is one drawing at any size: every length is a share of the page's width", () => {
  expect(css).toContain("container-type: inline-size;");
  expect(css).toContain("aspect-ratio: var(--paper-ratio);");
  // Paper is white with black ink in either theme, and prints its one tint.
  expect(css).toContain("background: var(--color-paper);");
  expect(css).toContain("print-color-adjust: exact;");
});

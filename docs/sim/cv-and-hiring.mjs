// The browser checks of two contracts, end to end against a running server, with pass or fail:
//   docs/tasks/M2-46.md test 4: a CV pasted, each of the eight formats printed to PDF is one
//     US Letter page whose text holds every fact of the CV; at 320 wide with the reader's text
//     at twice its size, the CV, its editor, the applications and the hiring screens do not
//     scroll sideways.
//   docs/tasks/M2-47.md test 5: a company, a complete draft, refused before the operator
//     verifies the person, verified with `app companies verify`, published, and opened by a
//     candidate at /jobs/{id} with its way to apply.
// Usage: node cv-and-hiring.mjs <base> <app binary> <database url for the app>
// Run from a folder with playwright-core in node_modules; needs Chrome at
// /usr/bin/google-chrome, and pdfinfo and pdftotext (poppler). Exits 1 on any failure.
import { execFileSync } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";

const [BASE = "http://localhost:8080", APP = "target/release/app", DATABASE] = process.argv.slice(2);
const OUT = mkdtempSync(join(tmpdir(), "cv-and-hiring-"));
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
let failures = 0;
const check = (ok, what) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures += 1;
};

/** A new person through sign-up and the ten questions; with a CV pasted, or added later. */
async function person(prefix, cv) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  const page = await context.newPage();
  const step = (k) => page.getByRole("heading", { name: new RegExp(`^Step ${k} of 10`) }).waitFor();
  const next = () => page.getByRole("button", { name: "Continue" }).click();
  const email = `${prefix}-${Date.now()}@example.ca`;
  await page.goto(`${BASE}/sign-up`);
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password").fill("a long enough password");
  await page.getByLabel("I am 16 or older").check();
  await page.getByRole("button", { name: "Create account" }).click();
  await step(1); await page.getByLabel("Applying now", { exact: true }).check(); await next();
  await step(2); await page.getByLabel("Citizen or permanent resident", { exact: true }).check(); await next();
  await step(3); await page.getByRole("combobox", { name: "Add a role" }).fill("data an");
  await page.getByRole("option").first().click(); await next();
  await step(4); await page.getByLabel("2 to 7 years").check(); await next();
  await step(5); await page.getByLabel("Remote within Canada").check(); await next();
  await step(6); await page.getByLabel("A start-up", { exact: true }).check(); await next();
  await step(7); await page.getByRole("radio").first().check(); await next();
  await step(8); await page.getByLabel("Decide later", { exact: true }).check(); await next();
  await step(9); await page.getByLabel("Up to 5").check(); await next();
  await step(10);
  if (cv) {
    await page.getByRole("button", { name: "Paste the text instead" }).click();
    await page.getByLabel(/CV as text/).first().fill(cv);
    await page.getByRole("button", { name: /Use this text/ }).click();
  } else {
    await page.getByRole("button", { name: "Add it later" }).click();
  }
  await page.getByRole("heading", { name: /You're all set/ }).waitFor({ timeout: 30000 });
  return { context, page, email };
}

const api = (page, method, path, body) =>
  page.evaluate(
    async ([method, path, body]) => {
      const response = await fetch(path, {
        method,
        headers: { "Content-Type": "application/json" },
        body: body === undefined ? undefined : JSON.stringify(body),
      });
      return { status: response.status, json: await response.json().catch(() => null) };
    },
    [method, path, body],
  );

// M2-46: eight formats, each printed to one Letter page holding every fact.
const ada = await person(
  "cv",
  "Ada Lovelace\nData Analyst, Shopify, 2022 to present\nBuilt weekly revenue dashboards in SQL and Python\nEducation: BMath, University of Waterloo, 2020\nSkills: SQL, Python",
);
let cv;
for (let i = 0; i < 60; i++) {
  cv = await api(ada.page, "GET", "/api/v1/cv");
  if (cv.status === 200) break;
  await ada.page.waitForTimeout(500);
}
check(cv.status === 200, `the CV was read (GET /api/v1/cv ${cv.status})`);
await api(ada.page, "PUT", "/api/v1/cv", { contact: { name: "Ada Lovelace", phone: "416 555 0100", location: "Toronto, ON" } });
cv = await api(ada.page, "GET", "/api/v1/cv");
const facts = [];
const gather = (value) => {
  if (typeof value === "string") {
    if (value.trim()) facts.push(value.trim());
  } else if (Array.isArray(value)) value.forEach(gather);
  else if (value && typeof value === "object") Object.values(value).forEach(gather);
};
gather(cv.json?.cv?.content);
check(facts.length >= 4, `the CV has facts to look for (${facts.length})`);
const plain = (text) => text.replace(/[‐-―]/g, "-").replace(/\s+/g, " ").toLowerCase();
await ada.page.goto(`${BASE}/cv`);
await ada.page.getByRole("heading", { name: "Choose a format" }).waitFor();
for (const name of ["Classic", "Modern", "Minimal", "Executive", "Editorial", "Technical", "Sidebar", "Plain"]) {
  await ada.page.getByRole("button", { name, exact: true }).click();
  await ada.page.getByRole("heading", { level: 2, name }).waitFor();
  await ada.page.waitForTimeout(300);
  await ada.page.emulateMedia({ media: "print" });
  const file = join(OUT, `${name}.pdf`);
  await ada.page.pdf({ path: file, format: "Letter", preferCSSPageSize: true, printBackground: true });
  await ada.page.emulateMedia({ media: "screen" });
  const info = execFileSync("pdfinfo", [file]).toString();
  const pages = Number(info.match(/Pages:\s+(\d+)/)?.[1]);
  const letter = /Page size:\s+612 x 792 pts/.test(info);
  const text = plain(execFileSync("pdftotext", [file, "-"]).toString());
  const missing = facts.filter((fact) => !text.includes(plain(fact)) && !text.replace(/ /g, "").includes(plain(fact).replace(/ /g, "")));
  check(pages === 1 && letter && missing.length === 0, `${name}: ${pages} page, Letter ${letter}, missing ${JSON.stringify(missing)}`);
}

// 320 wide, text at twice its size: nothing makes the page scroll sideways.
const narrow = await browser.newContext({ viewport: { width: 320, height: 640 }, storageState: await ada.context.storageState() });
const small = await narrow.newPage();
const sideways = async (label) => {
  await small.addStyleTag({ content: "html { font-size: 200% !important; }" });
  await small.waitForTimeout(400);
  const over = await small.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  check(over <= 0, `320 wide, text at 200%, ${label}: ${over > 0 ? `${over}px sideways` : "no sideways scroll"}`);
};
await small.goto(`${BASE}/cv`);
await small.getByRole("heading", { name: "Choose a format" }).waitFor();
await sideways("the CV");
await small.getByRole("button", { name: "Edit", exact: true }).click();
await sideways("the CV's editor");
await small.goto(`${BASE}/applications`);
await small.getByRole("heading", { name: "Applications" }).first().waitFor();
await sideways("applications");
await small.goto(`${BASE}/employer`);
await small.getByRole("heading", { name: "Hiring" }).first().waitFor();
await sideways("hiring");

// M2-47: a company, a draft, verified by the operator, published, opened by a candidate.
const employer = await person("hiring", null);
const made = await api(employer.page, "POST", "/api/v1/employer/companies", { name: `Northwind Check ${Date.now()}` });
const company = made.json?.companies?.[0];
check(made.status === 201 && company?.status === "pending", `a company asked for: ${made.status}, ${company?.status}`);
const draft = await api(employer.page, "POST", `/api/v1/employer/companies/${company.id}/postings`, { title: "Data Analyst" });
const id = draft.json?.posting?.id;
const complete = {
  title: "Data Analyst", employment_type: "full_time", workplace: "remote", location: "", vacancies: 1,
  overview: "You will build the revenue reporting our finance team runs on, with two other analysts.",
  responsibilities: ["Build weekly revenue dashboards"], required: ["Two years of SQL"],
  pay_min: 80000, pay_max: 95000, currency: "CAD", existing_vacancy: true, uses_ai: false, apply_by: "link", apply_to: "https://northwind.example/careers/analyst",
  audience: { roles: ["data-analyst"], levels: [], cities: [] },
};
const written = await api(employer.page, "PUT", `/api/v1/employer/postings/${id}`, complete);
check(draft.status === 201 && written.status === 200 && written.json?.posting?.problems?.length === 0, `a complete draft: ${draft.status}, ${written.status}`);
const early = await api(employer.page, "POST", `/api/v1/employer/postings/${id}/status`, { status: "published" });
check(early.status === 403 && early.json?.error?.code === "company_unverified", `publishing before the operator verifies: ${early.status} ${early.json?.error?.code}`);
const said = execFileSync(APP, ["companies", "verify", company.slug, employer.email], {
  env: { ...process.env, ...(DATABASE ? { APP_DATABASE_URL: DATABASE } : {}) },
}).toString().trim();
console.log(`     the operator: ${said}`);
const published = await api(employer.page, "POST", `/api/v1/employer/postings/${id}/status`, { status: "published" });
check(published.status === 200 && published.json?.posting?.status === "published", `publishing once verified: ${published.status}`);
const job = published.json?.posting?.job_id;
await ada.page.goto(`${BASE}/jobs/${job}`);
// The job page loads on first use: wait for its title before looking for the way to apply.
const title = await ada.page.getByRole("heading", { name: "Data Analyst" }).first().waitFor({ timeout: 15000 }).then(() => true, () => false);
const apply = await ada.page.getByRole("link", { name: /Apply on the employer/ }).count();
check(title && apply === 1, `a candidate opens /jobs/${job}: the title ${title}, a way to apply ${apply}`);

await browser.close();
console.log(failures ? `${failures} checks failed` : "every check passed");
process.exit(failures ? 1 : 0);

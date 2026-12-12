// Stored text shown back in a real browser (SECURITY.md): an employer's posting and company,
// and a person's own CV, are filled with markup that would run if any screen drew it as HTML.
// Each screen that shows it is opened; nothing may run, no hostile element may exist, and no
// link may lead to a script. Exits 1 otherwise. Sandbox only.
// Usage: node xss.mjs <base> <app binary> <database url for the app>
// Run from a folder with playwright-core in node_modules; Chrome at /usr/bin/google-chrome.
import { execFileSync } from "node:child_process";
import { chromium } from "playwright-core";

const [BASE = "http://localhost:8080", APP = "target/release/app", DATABASE] = process.argv.slice(2);
const RUN = Date.now().toString(36);
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
let failures = 0;
const check = (ok, what, detail = "") => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok ? "" : ` :: ${detail}`}`);
  if (!ok) failures += 1;
};
const BAD = [
  `<img src=x onerror="window.__ran=1">`,
  `<script>window.__ran=1</script>`,
  `<svg onload="window.__ran=1">`,
  `"><iframe srcdoc="<script>parent.__ran=1</script>">`,
  `<a href="javascript:window.__ran=1">x</a>`,
  `{{constructor.constructor('window.__ran=1')()}}`,
].join(" ");

async function person(name, answers) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  const page = await context.newPage();
  let ran = false;
  page.on("dialog", (dialog) => {
    ran = true;
    void dialog.dismiss();
  });
  await page.goto(`${BASE}/sign-in`);
  const api = (method, path, body) =>
    page.evaluate(
      async ([method, path, body]) => {
        const response = await fetch(path, { method, headers: { "Content-Type": "application/json" }, body: body === undefined ? undefined : JSON.stringify(body) });
        return { status: response.status, json: await response.json().catch(() => null) };
      },
      [method, path, body],
    );
  const email = `xss-${name}-${RUN}@example.ca`;
  await api("POST", "/api/v1/auth/sign-up", { email, password: "a long enough password", age_confirmed: true });
  if (answers) {
    const steps = [[1, { value: "now" }], [2, { value: "citizen_pr" }], [3, { roles: ["data-analyst"] }], [4, { value: "mid" }], [5, { mode: "remote" }], [6, { kind: "startup", companies: [BAD.slice(0, 60)] }], [7, { floor: 60000 }], [8, { value: "copilot" }], [9, { value: 5 }]];
    for (const [step, body] of steps) await api("PUT", `/api/v1/profile/answers/${step}`, body);
    await api("POST", "/api/v1/profile/cv/text", { text: `Ada ${BAD}\nData Analyst, Shopify, 2022 to present\nBuilt dashboards ${BAD}\nSkills: SQL, ${BAD}` });
    for (let i = 0; i < 40; i++) {
      if ((await api("GET", "/api/v1/profile/cv")).json?.document?.status === "done") break;
      await page.waitForTimeout(250);
    }
  }
  /** Opens a screen and says whether anything hostile ran or was drawn as markup. */
  const look = async (path, ready) => {
    await page.goto(BASE + path);
    await ready(page).waitFor({ timeout: 20000 });
    await page.waitForTimeout(500);
    const found = await page.evaluate(() => ({
      ran: window.__ran === 1,
      elements: document.querySelectorAll("#root script, #root iframe, #root img[src='x'], #root svg[onload], #root [onerror], #root [onload]").length,
      links: [...document.querySelectorAll("a[href]")].map((a) => a.getAttribute("href")).filter((href) => /^\s*(javascript|data|vbscript):/i.test(href)).length,
      shown: document.body.innerText.includes("window.__ran"),
    }));
    check(!ran && !found.ran && found.elements === 0 && found.links === 0, `${name} at ${path}: nothing ran, nothing was drawn as markup`, JSON.stringify(found));
    return found.shown;
  };
  return { page, api, email, look };
}

// An employer whose company and posting are hostile in every field that takes text.
const employer = await person("employer", true);
const made = await employer.api("POST", "/api/v1/employer/companies", { name: `Co ${RUN} <b>x</b>`, description: BAD });
const company = made.json?.companies?.[0];
const draft = await employer.api("POST", `/api/v1/employer/companies/${company.id}/postings`, { title: "x" });
const id = draft.json?.posting?.id;
const posting = {
  title: `Data Analyst <img src=x onerror="window.__ran=1">`, employment_type: "full_time", workplace: "remote", location: BAD.slice(0, 80), vacancies: 1,
  overview: `${BAD} You will build the revenue reporting our finance team runs on, with two other analysts.`,
  responsibilities: [BAD], required: [BAD], preferred: [BAD], benefits: [BAD], questions: [BAD.slice(0, 200)],
  pay_min: 80000, pay_max: 95000, currency: "CAD", existing_vacancy: true, uses_ai: false, apply_by: "link", apply_to: "https://northwind.example/careers/analyst",
  audience: { roles: ["data-analyst"], levels: [], cities: [] },
};
let written = await employer.api("PUT", `/api/v1/employer/postings/${id}`, posting);
if (written.status !== 200) {
  // Fields this server does not know are refused whole: send the ones it named no problem with.
  for (const key of ["preferred", "benefits"]) delete posting[key];
  written = await employer.api("PUT", `/api/v1/employer/postings/${id}`, posting);
}
check(written.status === 200, "the hostile posting is kept as text", `${written.status} ${JSON.stringify(written.json).slice(0, 200)}`);
execFileSync(APP, ["companies", "verify", company.slug, employer.email], { env: { ...process.env, ...(DATABASE ? { APP_DATABASE_URL: DATABASE } : {}) } });
const published = await employer.api("POST", `/api/v1/employer/postings/${id}/status`, { status: "published" });
check(published.status === 200, "and published", `${published.status} ${JSON.stringify(published.json).slice(0, 200)}`);
const job = published.json?.posting?.job_id;

await employer.look("/employer", (page) => page.getByRole("heading", { name: "Hiring" }).first());
await employer.look(`/employer/postings/${id}`, (page) => page.getByRole("button", { name: /Save|Publish|Pause/ }).first());

// A candidate whose own CV and answers are hostile, looking at their screens and at that role.
const candidate = await person("candidate", true);
const shown = await candidate.look(`/jobs/${job}`, (page) => page.getByRole("heading", { level: 1 }).first());
check(shown, "the posting's markup is shown to the candidate as the text it is");
await candidate.api("PUT", "/api/v1/cv", { contact: { name: BAD.slice(0, 100), email: "a@b.ca", phone: BAD.slice(0, 40), location: BAD.slice(0, 80), link: "javascript:window.__ran=1" } });
await candidate.look("/cv", (page) => page.getByRole("heading", { name: "Choose a format" }));
await candidate.look("/", (page) => page.getByRole("heading", { name: "Your matches" }));
await candidate.look("/applications", (page) => page.getByRole("heading", { name: "Applications" }).first());
await candidate.look("/settings", (page) => page.getByRole("heading", { level: 1 }).first());

await browser.close();
console.log(failures ? `${failures} checks failed` : "every check passed");
process.exit(failures ? 1 : 0);

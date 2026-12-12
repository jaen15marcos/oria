// Usage: node new-screens.mjs <base> <app binary> <database url>, from a folder with playwright-core and axe-core,
// against the release server on a built site; screenshots go to /tmp/sim/new-shots.
// Screenshots of every screen this pass changed, at 390 and 1440, light and dark, with axe
// on each; and the checks that need a real browser (no sideways scroll, text at twice its size).
import { execFileSync } from "node:child_process";
import { chromium } from "playwright-core";
import { readFileSync } from "node:fs";
const axeSource = readFileSync("node_modules/axe-core/axe.min.js", "utf8");

const [BASE, APP, DATABASE] = process.argv.slice(2);
const RUN = Date.now().toString(36);
const OUT = "/tmp/sim/new-shots";
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
let failures = 0;
const check = (ok, what, detail = "") => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok ? "" : ` :: ${detail}`}`);
  if (!ok) failures += 1;
};

async function person(name, answers) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  const page = await context.newPage();
  await page.goto(`${BASE}/sign-in`);
  const api = (method, path, body) =>
    page.evaluate(async ([method, path, body]) => {
      const response = await fetch(path, { method, headers: { "Content-Type": "application/json" }, body: body === undefined ? undefined : JSON.stringify(body) });
      return { status: response.status, json: await response.json().catch(() => null) };
    }, [method, path, body]);
  const email = `shots-${name}-${RUN}@example.ca`;
  await api("POST", "/api/v1/auth/sign-up", { email, password: "a long enough password", age_confirmed: true });
  if (answers) {
    const steps = [[1, { value: "now" }], [2, { value: "citizen_pr" }], [3, { roles: ["data-analyst"] }], [4, { value: "mid" }], [5, { mode: "remote" }], [6, { kind: "startup", companies: [] }], [7, { floor: 60000 }], [8, { value: "copilot" }], [9, { value: 5 }]];
    for (const [step, body] of steps) await api("PUT", `/api/v1/profile/answers/${step}`, body);
    await api("POST", "/api/v1/profile/cv/text", { text: "Ada Lovelace\nData Analyst, Shopify, 2022 to present\nBuilt revenue dashboards in SQL and Python\nSkills: SQL, Python" });
    for (let i = 0; i < 40; i++) {
      if ((await api("GET", "/api/v1/profile/cv")).json?.document?.status === "done") break;
      await page.waitForTimeout(250);
    }
  }
  const cookies = await context.cookies();
  return { page, context, api, email, cookies };
}

async function shoot(cookies, path, name, ready, act) {
  for (const [width, height] of [[390, 844], [1440, 900]]) {
    for (const scheme of ["light", "dark"]) {
      const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 1, hasTouch: width < 600 });
      if (cookies) await context.addCookies(cookies);
      const page = await context.newPage();
      await page.goto(BASE + path);
      await ready(page).waitFor({ timeout: 20000 });
      if (act) await act(page);
      await page.waitForTimeout(400);
      const wide = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
      check(!wide, `${name} ${width} ${scheme}: nothing runs off the side`);
      await page.evaluate(axeSource);
      const axe = await page.evaluate(() => window.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "best-practice"] }));
      check(axe.violations.length === 0, `${name} ${width} ${scheme}: axe finds nothing`, axe.violations.map((v) => `${v.id}: ${v.nodes[0]?.target} ${v.nodes[0]?.failureSummary ?? ""}`).join("; "));
      await page.screenshot({ path: `${OUT}/${name}-${width}-${scheme}.png`, fullPage: true });
      if (width === 390 && scheme === "light") {
        // Text at twice its size: nothing wider than the screen.
        await page.addStyleTag({ content: "html { font-size: 200% !important }" });
        await page.waitForTimeout(300);
        const big = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
        check(!big, `${name} 390, text doubled: nothing runs off the side`);
        await page.screenshot({ path: `${OUT}/${name}-390-text200.png`, fullPage: true });
      }
      await context.close();
    }
  }
}

execFileSync("mkdir", ["-p", OUT]);
// An employer, verified, with a published role and an invitation made.
const employer = await person("employer", true);
const made = await employer.api("POST", "/api/v1/employer/companies", { name: `Northwind ${RUN}` });
const company = made.json.companies[0];
execFileSync(APP, ["companies", "verify", company.slug, employer.email], { env: { ...process.env, APP_DATABASE_URL: DATABASE } });
const details = {
  title: "Data Analyst", employment_type: "full_time", workplace: "hybrid", location: "Toronto, ON", vacancies: 1,
  overview: "You will build the reporting our finance team runs on, working with two other analysts and the controller.",
  responsibilities: ["Build and maintain revenue dashboards"], required: ["Three years of SQL"],
  pay_min: 80000, pay_max: 95000, currency: "CAD", existing_vacancy: true, uses_ai: false,
  apply_by: "link", apply_to: "https://northwind.example/careers/analyst",
  audience: { roles: ["data-analyst"], levels: ["mid"], cities: [] },
};
const draft = await employer.api("POST", `/api/v1/employer/companies/${company.id}/postings`, details);
const posting = draft.json.posting.id;
const published = await employer.api("POST", `/api/v1/employer/postings/${posting}/status`, { status: "published" });
check(published.status === 200, "the role is published with its pay and both statements", JSON.stringify(published.json));
const invite = await employer.api("POST", `/api/v1/employer/companies/${company.id}/invites`, { role: "recruiter" });
check(invite.status === 201, "an invitation link is made");

const candidate = await person("candidate", true);
await shoot(candidate.cookies, `/jobs/${posting}`, "role-page", (p) => p.getByRole("button", { name: "Report this posting" }));
await shoot(candidate.cookies, `/jobs/${posting}`, "report-sheet", (p) => p.getByRole("button", { name: "Report this posting" }), async (p) => {
  await p.getByRole("button", { name: "Report this posting" }).click();
  await p.getByRole("button", { name: "Send report" }).waitFor();
});
await shoot(employer.cookies, "/employer", "employer-people", (p) => p.getByRole("button", { name: "Make an invitation link" }), async (p) => {
  await p.getByRole("button", { name: "Make an invitation link" }).click();
  await p.getByLabel(/Send this link to your colleague/).waitFor();
});
const colleague = await person("colleague", true);
await shoot(colleague.cookies, `/employer/join/${invite.json.invite.token}`, "join", (p) => p.getByRole("button", { name: /^Join / }));
await shoot(null, "/sign-up", "sign-up", (p) => p.getByLabel(/Where did you hear about/));
// A stop link of a real email row.
const token = execFileSync("psql", [DATABASE, "-Atc", `INSERT INTO emails (user_id, to_address, kind, subject, body) SELECT id, email, 'reminder_3_days', 's', 'b' FROM users WHERE email = '${candidate.email}' RETURNING stop_token`]).toString().trim().split("\n")[0];
await shoot(null, `/stop/${token}`, "stop", (p) => p.getByRole("button", { name: "Stop the emails" }));
// Applications with a rate: two of the candidate's matches marked, one to an interview.
const jobs = execFileSync("psql", [DATABASE, "-Atc", `INSERT INTO matches (user_id, job_id, profile_version, rank, reason) SELECT u.id, j.id, 1, 0, 'Fits.' FROM users u, (SELECT id FROM jobs WHERE closed_at IS NULL ORDER BY posted_at DESC LIMIT 2) j WHERE u.email = '${candidate.email}' ON CONFLICT DO NOTHING RETURNING job_id`]).toString().trim().split("\n").filter(Boolean);
for (const [index, stage] of [[0, "sent"], [1, "sent"], [1, "interview"]]) {
  const moved = await candidate.api("PUT", `/api/v1/applications/${jobs[index]}`, { stage });
  check(moved.status === 200, `application ${index} moved to ${stage}`, JSON.stringify(moved.json));
}
await shoot(candidate.cookies, "/applications", "applications", (p) => p.getByRole("list", { name: "Your applications" }));
console.log(failures === 0 ? "every check passed" : `${failures} checks failed`);
await browser.close();
process.exit(failures === 0 ? 0 : 1);

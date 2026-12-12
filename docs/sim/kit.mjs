// Usage: node kit.mjs <base> <email> <job>, after tailor-e2e.mjs setup and prepare 0 ready (it prints both);
// the release server on a built site. Needs pdftotext.
// The apply kit once a CV is approved: 390 and 1440, light and dark; axe; and the printed page.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { chromium } from "playwright-core";
const [BASE, EMAIL, JOB] = process.argv.slice(2);
const axeSource = readFileSync("node_modules/axe-core/axe.min.js", "utf8");
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
let failures = 0;
const check = (ok, what, detail = "") => { console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok ? "" : ` :: ${detail}`}`); if (!ok) failures += 1; };
const first = await browser.newContext();
const page = await first.newPage();
await page.goto(`${BASE}/sign-in`);
const api = (method, path, body) => page.evaluate(async ([m, p, b]) => {
  const r = await fetch(p, { method: m, headers: { "Content-Type": "application/json" }, body: b === undefined ? undefined : JSON.stringify(b) });
  return { status: r.status, json: await r.json().catch(() => null) };
}, [method, path, body]);
check((await api("POST", "/api/v1/auth/sign-in", { email: EMAIL, password: "a long enough password" })).status === 200, "signed in");
await api("PUT", "/api/v1/cv", { contact: { name: "Ada Lovelace", email: EMAIL, phone: "416 555 0100", location: "Toronto, ON", link: "" } });
const approved = await api("POST", `/api/v1/matches/${JOB}/prepared/approve`);
check(approved.status === 200, "approved", JSON.stringify(approved.json));
const approved_lines = (approved.json?.prepared?.lines ?? []).map((line) => line.text);
const cookies = await first.cookies();
for (const [width, height] of [[390, 844], [1440, 900]]) for (const scheme of ["light", "dark"]) {
  const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, hasTouch: width < 600 });
  await context.addCookies(cookies);
  const p = await context.newPage();
  await p.goto(`${BASE}/matches/${JOB}/cv`);
  await p.getByRole("heading", { name: "Approved. Send it yourself" }).waitFor({ timeout: 20000 });
  await p.waitForTimeout(500);
  check(!(await p.evaluate(() => document.documentElement.scrollWidth > window.innerWidth)), `kit ${width} ${scheme}: nothing runs off the side`);
  await p.evaluate(axeSource);
  const axe = await p.evaluate(() => window.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "best-practice"] }));
  check(axe.violations.length === 0, `kit ${width} ${scheme}: axe finds nothing`, axe.violations.map((v) => v.id).join(","));
  await p.screenshot({ path: `/tmp/sim/new-shots/kit-${width}-${scheme}.png`, fullPage: true });
  if (width === 1440 && scheme === "light") {
    await p.emulateMedia({ media: "print" });
    await p.screenshot({ path: "/tmp/sim/new-shots/kit-print.png", fullPage: true });
    const pdf = await p.pdf({ format: "Letter", path: "/tmp/sim/new-shots/kit.pdf" });
    check(pdf.length > 1000, "the printed CV is a PDF");
    // Read back from the PDF itself: an element can be "visible" with no width and print nothing.
    const printed = execFileSync("pdftotext", ["-layout", "/tmp/sim/new-shots/kit.pdf", "-"]).toString();
    const lines = printed.split("\n").map((line) => line.trim()).filter(Boolean);
    const approved = approved_lines.every((line) => printed.includes(line));
    check(lines[0] === "Ada Lovelace" && approved && !/I sent it|Changed|Approve|Your CV/.test(printed), "the PDF holds the person's name, then every approved line, and nothing else", lines.slice(0, 6).join(" | "));
  }
  await context.close();
}
const sent = await api("POST", `/api/v1/matches/${JOB}/prepared/sent`);
check(sent.status === 200 && sent.json.prepared.sent === true, "I sent it is recorded");
console.log(failures === 0 ? "every check passed" : `${failures} failed`);
await browser.close();
process.exit(failures ? 1 : 0);

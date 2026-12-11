// Looks at the change view of a tailored CV (step 36) in a real browser: every width the owner
// named, light and dark, and 320 wide with the reader's text at twice its size; then a line
// changed, a change refused, the CV approved. Each screen is a PNG in OUT; axe scans the view
// and the open editor in light and dark. The script exits 1 if any page scrolls sideways or
// axe finds anything.
// Usage: node prepared-shots.mjs <base> <email> <job> [out]
// The person must have a ready tailored CV for <job> (the flag `tailoring` on), and the
// password the simulations use. Run from a folder with playwright-core and axe-core in its
// node_modules (as for docs/sim/axe.mjs), with Chrome at /usr/bin/google-chrome.
import { mkdirSync, readFileSync } from "node:fs";
import { chromium } from "playwright-core";

const axeSource = readFileSync("node_modules/axe-core/axe.min.js", "utf8");

const [BASE, EMAIL, JOB, OUT = "/tmp/sim/prepared-shots"] = process.argv.slice(2);
mkdirSync(OUT, { recursive: true });
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
let failures = 0;

async function signedIn(options) {
  const context = await browser.newContext(options);
  const page = await context.newPage();
  await page.goto(`${BASE}/sign-in`);
  await page.getByLabel("Email").fill(EMAIL);
  await page.getByLabel("Password").fill("a long enough password");
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByRole("heading", { name: "Your matches" }).waitFor();
  return { context, page };
}

async function scan(page, name) {
  await page.evaluate(axeSource);
  const result = await page.evaluate(() =>
    window.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "best-practice"] }),
  );
  for (const v of result.violations) {
    failures += 1;
    console.log(`AXE ${name}: ${v.id} (${v.impact}) ${v.nodes[0].target.join(" ")}`);
  }
  console.log(`axe ${name}: ${result.violations.length} violations`);
}

async function look(page, name) {
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  if (wide > 0) {
    failures += 1;
    console.log(`SIDEWAYS ${name}: ${wide}px`);
  }
  await page.screenshot({ path: `${OUT}/${name}.png`, fullPage: true });
  console.log(`shot ${name}${wide > 0 ? "" : ", no sideways scroll"}`);
}

for (const [width, height] of [[390, 844], [768, 1024], [1024, 768], [1440, 900]]) {
  for (const scheme of ["light", "dark"]) {
    const { context, page } = await signedIn({ viewport: { width, height }, colorScheme: scheme });
    await page.goto(`${BASE}/matches/${JOB}/cv`);
    await page.getByRole("button", { name: "Approve this CV" }).waitFor();
    await look(page, `${width}-${scheme}`);
    if (width === 390 || width === 1440) {
      await scan(page, `${width} ${scheme}`);
      await page.getByRole("button", { name: /^Change this line:/ }).first().click();
      await page.getByLabel("This line, in your words").waitFor();
      await scan(page, `${width} ${scheme} editing`);
    }
    await context.close();
  }
}

// 320 wide, text at twice its size.
{
  const { context, page } = await signedIn({ viewport: { width: 320, height: 640 } });
  await page.goto(`${BASE}/matches/${JOB}/cv`);
  await page.getByRole("button", { name: "Approve this CV" }).waitFor();
  await page.addStyleTag({ content: "html { font-size: 200% !important; }" });
  await look(page, "320-text-200");
  await context.close();
}

// A line changed, a change refused, the CV approved (390 wide, light).
{
  const { context, page } = await signedIn({ viewport: { width: 390, height: 844 } });
  await page.goto(`${BASE}/matches/${JOB}/cv`);
  const change = page.getByRole("button", { name: /^Change this line: Built/ }).first();
  await change.click();
  const field = page.getByLabel("This line, in your words");
  await field.fill("Built revenue dashboards at Google");
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByRole("alert").waitFor();
  await look(page, "390-refused");
  await field.fill("Built the weekly revenue dashboards in SQL and Python");
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByText("Built the weekly revenue dashboards in SQL and Python").waitFor();
  await page.getByRole("button", { name: "Approve this CV" }).click();
  await page.getByText("Approved. This is the CV to send for this role.").waitFor();
  await look(page, "390-approved");
  await context.close();
}

await browser.close();
console.log(failures ? `${failures} problems` : "no screen scrolls sideways; axe found nothing");
process.exit(failures ? 1 : 0);

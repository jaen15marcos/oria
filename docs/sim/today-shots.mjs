// Looks at "What needs you" on the home screen (step 40) in a real browser: 390, 768, 1024 and
// 1440 wide in light and dark, and 320 wide with the reader's text at twice its size; axe scans
// it at 390 and 1440. Exits 1 if the panel is missing, a page scrolls sideways, or axe finds
// anything. The person must have something waiting (a CV written and not approved, with the
// flag `tailoring` on, is enough) and the password the simulations use.
// Usage: node today-shots.mjs <base> <email> [out]   (from a folder with playwright-core and
// axe-core in node_modules, Chrome at /usr/bin/google-chrome)
import { mkdirSync, readFileSync } from "node:fs";
import { chromium } from "playwright-core";

const [BASE, EMAIL, OUT = "/tmp/sim/today-shots"] = process.argv.slice(2);
mkdirSync(OUT, { recursive: true });
const axeSource = readFileSync("node_modules/axe-core/axe.min.js", "utf8");
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
let failures = 0;
const fail = (what) => {
  failures += 1;
  console.log(`FAIL ${what}`);
};

async function home(options, text200 = false) {
  const context = await browser.newContext(options);
  const page = await context.newPage();
  await page.goto(`${BASE}/sign-in`);
  await page.getByLabel("Email").fill(EMAIL);
  await page.getByLabel("Password").fill("a long enough password");
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByRole("heading", { name: "Your matches" }).waitFor();
  const panel = page.getByRole("region", { name: "What needs you" });
  if (!(await panel.waitFor({ timeout: 10000 }).then(() => true, () => false))) fail("no panel");
  if (text200) await page.addStyleTag({ content: "html { font-size: 200% !important; }" });
  await page.waitForTimeout(300);
  return { context, page };
}

for (const [width, height] of [[390, 844], [768, 1024], [1024, 768], [1440, 900], [320, 640]]) {
  for (const scheme of width === 320 ? ["light"] : ["light", "dark"]) {
    const name = width === 320 ? "320-text-200" : `${width}-${scheme}`;
    const { context, page } = await home({ viewport: { width, height }, colorScheme: scheme }, width === 320);
    const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    if (over > 0) fail(`${name}: ${over}px sideways`);
    await page.screenshot({ path: `${OUT}/${name}.png` });
    if (width === 390 || width === 1440) {
      await page.evaluate(axeSource);
      const result = await page.evaluate(() =>
        window.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "best-practice"] }),
      );
      for (const v of result.violations) fail(`axe ${name}: ${v.id} ${v.nodes[0].target.join(" ")}`);
    }
    console.log(`looked at ${name}`);
    await context.close();
  }
}
await browser.close();
console.log(failures ? `${failures} problems` : "every check passed");
process.exit(failures ? 1 : 0);

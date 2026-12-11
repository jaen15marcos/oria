// Runs axe on every screen, light and dark, phone and desktop: node axe.mjs
import { chromium } from "playwright-core";
import { readFileSync } from "node:fs";
const axeSource = readFileSync("node_modules/axe-core/axe.min.js", "utf8");
const BASE = "http://localhost:8080";
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
let total = 0;
for (const [width, height] of [[390, 844], [1440, 900]]) for (const scheme of ["light", "dark"]) {
  const ctx = await browser.newContext({ viewport: { width, height }, colorScheme: scheme });
  const page = await ctx.newPage();
  const check = async (name) => {
    await page.waitForTimeout(400);
    await page.evaluate(axeSource);
    const result = await page.evaluate(() => window.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "best-practice"] }));
    for (const v of result.violations) {
      total += 1;
      console.log(`${width} ${scheme} ${name}: ${v.id} (${v.impact}) ${v.nodes.length}x ${v.nodes[0].target.join(" ")} :: ${v.nodes[0].failureSummary.split("\n").slice(1, 2).join(" ").trim().slice(0, 160)}`);
    }
  };
  const step = (k) => page.getByRole("heading", { name: new RegExp(`^Step ${k} of 10`) }).waitFor();
  const next = () => page.getByRole("button", { name: "Continue" }).click();
  // The first page: as it opens, with everything revealed, each step of the demo, and (on a
  // phone) the menu open.
  await page.goto(BASE); await page.getByRole("heading", { level: 1, name: "The world is for the brave." }).waitFor();
  await page.waitForTimeout(1600); // its one entrance has played: a button is not measured mid-fade
  await check("first page");
  const tall = await page.evaluate(() => document.documentElement.scrollHeight);
  for (let y = 0; y < tall; y += height / 2) { await page.evaluate((y) => window.scrollTo({ top: y, behavior: "instant" }), y); await page.waitForTimeout(150); }
  await page.waitForTimeout(900); await check("first page, all shown");
  for (const name of ["Your CV", "Matches"]) { await page.getByRole("radio", { name }).click(); await page.waitForTimeout(900); await check(`first page, ${name}`); }
  if (width < 768) { await page.evaluate(() => window.scrollTo({ top: 0, behavior: "instant" })); await page.getByRole("button", { name: "Open the menu" }).click(); await check("first page, menu open"); await page.keyboard.press("Escape"); }
  await page.goto(`${BASE}/sign-in`); await page.getByLabel("Email").waitFor(); await check("sign-in");
  await page.getByRole("button", { name: "Sign in" }).click(); await check("sign-in error");
  await page.goto(`${BASE}/sign-up`);
  const email = `axe${Date.now()}@example.ca`;
  await page.getByLabel("Email").fill(email); await page.getByLabel("Password").fill("a long enough password");
  await page.getByLabel("I am 16 or older").check(); await check("sign-up");
  await page.getByRole("button", { name: "Create account" }).click();
  await step(1); await check("q1");
  await page.getByLabel("Applying now", { exact: true }).check(); await next();
  await step(2); await page.getByLabel("Citizen or permanent resident", { exact: true }).check(); await next();
  await step(3); const role = page.getByRole("combobox", { name: "Add a role" });
  await role.fill("soft"); await check("q3 picker open");
  await page.getByRole("option").first().click(); await check("q3 chosen"); await next();
  await step(4); await page.getByLabel("2 to 7 years").check(); await next();
  await step(5); await page.getByLabel("Remote within Canada").check(); await next();
  await step(6); await check("q6"); await page.getByLabel("A start-up", { exact: true }).check(); await next();
  await step(7); await page.getByRole("radio").first().waitFor(); await page.getByRole("radio").first().check(); await next();
  await step(8); await page.getByLabel("Decide later", { exact: true }).check(); await next();
  await step(9); await page.getByLabel("Up to 5").check(); await next();
  await step(10); await check("q10");
  await page.getByRole("button", { name: "Paste the text instead" }).click(); await check("q10 paste");
  await page.getByRole("button", { name: "Add it later" }).click();
  await page.getByRole("heading", { name: /You're all set/ }).waitFor(); await page.waitForTimeout(1200); await check("done");
  await next(); await page.getByRole("heading", { name: "Your matches" }).waitFor(); await page.waitForTimeout(600); await check("home");
  // A role kept, and one turned down with its Undo on screen.
  const save = page.getByRole("button", { name: /^Save: / });
  if (await save.count()) { await save.first().click(); await page.getByRole("button", { name: /^Saved: / }).first().waitFor(); await check("home, a role saved"); }
  const no = page.getByRole("button", { name: /^Not for me: / });
  if ((await no.count()) > 1) { await no.last().click(); await page.getByRole("button", { name: "Undo" }).waitFor(); await check("home, a role turned down"); }
  await page.getByRole("link", { name: "Settings" }).click(); await page.getByRole("heading", { name: "Settings" }).waitFor(); await check("settings");
  // One question again, to change its answer.
  await page.getByRole("link", { name: /^Experience/ }).click(); await page.getByRole("heading", { name: "How much experience?" }).waitFor(); await check("an answer being changed");
  await page.getByRole("link", { name: "Settings" }).click(); await page.getByRole("heading", { name: "Settings" }).waitFor();
  // A new CV, from the settings: the form, then the box for pasted text.
  await page.getByRole("link", { name: "Add a new CV" }).click(); await page.getByRole("heading", { name: "Add a new CV" }).waitFor(); await check("a new CV");
  await page.getByRole("button", { name: "Paste the text instead" }).click(); await page.getByLabel("Your CV as text").waitFor(); await check("a new CV, pasted");
  await page.getByRole("link", { name: "Settings" }).click(); await page.getByRole("heading", { name: "Settings" }).waitFor();
  await page.getByRole("button", { name: "Delete account" }).click(); await page.getByRole("dialog").waitFor(); await check("delete sheet");
  await ctx.close();
}
await browser.close();
console.log("violations:", total);

// M1's acceptance (spec 14): "a new user goes from landing page to first matches in under
// three minutes on a phone". Walks the hurried graduate from the first page to the first
// matches on a throttled phone (390 by 844, touch, the CPU four times slower, 9 Mbit/s and
// 170 ms of round trip, as render.mjs) and measures the time the person waits on the product
// at each step: from a tap to the next screen ready. What is left of three minutes is the
// person's own time to read and answer. Usage: node phone-minutes.mjs <base>, against the
// release server with the stand-in model; run it on an otherwise idle machine.
import { chromium } from "playwright-core";

const BASE = process.argv[2] ?? "http://localhost:8080";
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true });
const page = await ctx.newPage();
const client = await ctx.newCDPSession(page);
await client.send("Network.enable");
await client.send("Network.emulateNetworkConditions", {
  offline: false, latency: 170, downloadThroughput: (9_000_000 / 8) | 0, uploadThroughput: (9_000_000 / 8) | 0,
});
await client.send("Emulation.setCPUThrottlingRate", { rate: 4 });

const waits = [];
async function waited(what, action, ready) {
  const t = performance.now();
  await action();
  await ready();
  waits.push([what, performance.now() - t]);
}
const step = (n) => () => page.getByRole("heading", { name: new RegExp(`^Step ${n} of 10`) }).waitFor({ timeout: 60_000 });
const pick = (label) => () => page.getByLabel(label, { exact: true }).check();
const go = () => page.getByRole("button", { name: "Continue" }).click();

const started = performance.now();
await waited("the first page", () => page.goto(BASE), () => page.getByRole("heading", { level: 1 }).first().waitFor());
await waited("sign-up", () => page.getByRole("link", { name: "Create your account" }).first().click(), () => page.getByLabel("Email").waitFor());
await page.getByLabel("Email").fill(`phone${Date.now()}@example.ca`);
await page.getByLabel("Password").fill("a long enough password");
await page.getByLabel("I am 16 or older").check();
await waited("account made", () => page.getByRole("button", { name: "Create account" }).click(), step(1));
await pick("Applying now")(); await waited("question 1", go, step(2));
await pick("Citizen or permanent resident")(); await waited("question 2", go, step(3));
await page.getByRole("combobox", { name: "Add a role" }).fill("software");
await page.getByRole("option", { name: "Software engineer" }).click();
await waited("question 3", go, step(4));
await pick("Student or under 2 years")(); await waited("question 4", go, step(5));
await page.getByLabel("In a city, on-site or hybrid").check();
await page.getByRole("combobox", { name: "City" }).fill("toro");
await page.getByRole("option", { name: "Toronto, ON" }).click();
await waited("question 5", go, step(6));
await pick("A start-up")(); await waited("question 6", go, step(7));
await page.getByRole("radio").first().waitFor();
await page.getByRole("radio").first().check(); await waited("question 7", go, step(8));
await pick("Decide later")(); await waited("question 8", go, step(9));
await pick("Up to 5")(); await waited("question 9", go, step(10));
await waited(
  "first matches",
  () => page.getByRole("button", { name: "Add it later" }).click(),
  () => page.locator(".match").first().waitFor({ timeout: 60_000 }),
);
const total = (performance.now() - started) / 1000;
const waiting = waits.reduce((sum, [, ms]) => sum + ms, 0) / 1000;
const matches = await page.locator(".match").count();
for (const [what, ms] of waits) console.log(`${what.padEnd(16)} ${(ms / 1000).toFixed(2)} s`);
console.log(JSON.stringify({ matches, waiting_s: +waiting.toFixed(1), scripted_total_s: +total.toFixed(1), left_for_the_person_s: +(180 - waiting).toFixed(1) }));
await browser.close();
process.exit(matches > 0 && waiting < 60 ? 0 : 1);

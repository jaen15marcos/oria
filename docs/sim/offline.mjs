// Usage: node offline.mjs <base>, against a built site (npm run build) served by the app.
// Checks in Chrome that the worker installs, the manifest is read, the API is never cached,
// and the app opens from the kept shell with the network gone.
import { chromium } from "playwright-core";
const base = process.argv[2];
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
const context = await browser.newContext();
const page = await context.newPage();
const errors = [];
page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
page.on("pageerror", (e) => errors.push(String(e)));
await page.goto(base + "/");
await page.waitForFunction(() => navigator.serviceWorker?.controller || navigator.serviceWorker.ready.then(() => true), null, { timeout: 15000 });
await page.evaluate(() => navigator.serviceWorker.ready);
await page.reload();
await page.waitForFunction(() => !!navigator.serviceWorker.controller, null, { timeout: 15000 });
const manifest = await page.evaluate(async () => (await fetch("/manifest.webmanifest")).json());
const kept = await page.evaluate(async () => {
  const cache = await caches.open("oria-v1");
  return (await cache.keys()).map((r) => new URL(r.url).pathname);
});
await context.setOffline(true);
await page.goto(base + "/sign-in").catch((e) => errors.push("offline goto: " + e));
const heading = await page.locator("h1").first().textContent({ timeout: 10000 }).catch(() => null);
console.log(JSON.stringify({
  manifest: manifest.name,
  kept_api: kept.filter((p) => p.startsWith("/api/")),
  kept_count: kept.length,
  kept_shell: kept.includes("/"),
  offline_heading: heading,
  errors,
}));
await browser.close();
// Fails when an API answer was kept, the shell was not, or nothing opened offline.
const failed = kept.some((p) => p.startsWith("/api/")) || !kept.includes("/") || !heading;
console.log(failed ? "FAIL" : "every check passed");
process.exit(failed ? 1 : 0);

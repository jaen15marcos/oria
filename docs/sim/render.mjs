// Time to first render of the main views, as a person on a phone connection sees it: a cold
// cache, 4G-like network (9 Mbit/s down, 170 ms round trip) and a 4x slower CPU, through
// Chrome's own throttling. For each view: milliseconds from the start of navigation until its
// content is on screen, the requests made and the bytes received. Median of 5 loads.
// Usage: node render.mjs <base> <email>   (a person with matches; the simulations' password)
// Run from a folder with playwright-core in node_modules; Chrome at /usr/bin/google-chrome.
import { chromium } from "playwright-core";

const [BASE, EMAIL] = process.argv.slice(2);
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });
const VIEWS = [
  ["first page, signed out", "/", (page) => page.getByRole("heading", { level: 1 }).first()],
  ["matches (home)", "/", (page) => page.getByRole("list", { name: "Roles that fit you" })],
  ["applications", "/applications", (page) => page.getByRole("heading", { name: "Applications" }).first()],
  ["your CV", "/cv", (page) => page.getByRole("heading", { name: "Choose a format" })],
  ["hiring", "/employer", (page) => page.getByRole("heading", { name: "Hiring" }).first()],
];

// Sign in once without throttling and keep the session.
const setup = await browser.newContext();
const first = await setup.newPage();
await first.goto(`${BASE}/sign-in`);
await first.getByLabel("Email").fill(EMAIL);
await first.getByLabel("Password").fill("a long enough password");
await first.getByRole("button", { name: "Sign in" }).click();
await first.getByRole("heading", { name: "Your matches" }).waitFor();
const session = await setup.storageState();
await setup.close();

const median = (values) => values.sort((a, b) => a - b)[Math.floor(values.length / 2)];
console.log("view".padEnd(26), "render_ms".padStart(9), "requests".padStart(9), "kilobytes".padStart(10));
for (const [name, path, content] of VIEWS) {
  const times = [];
  let requests = 0;
  let bytes = 0;
  for (let run = 0; run < 5; run++) {
    const context = await browser.newContext({
      viewport: { width: 390, height: 844 },
      ...(name.includes("signed out") ? {} : { storageState: session }),
    });
    const page = await context.newPage();
    const client = await context.newCDPSession(page);
    await client.send("Network.enable");
    await client.send("Network.emulateNetworkConditions", {
      offline: false, latency: 170, downloadThroughput: (9_000_000 / 8) | 0, uploadThroughput: (9_000_000 / 8) | 0,
    });
    await client.send("Emulation.setCPUThrottlingRate", { rate: 4 });
    let count = 0;
    let received = 0;
    client.on("Network.responseReceived", () => (count += 1));
    client.on("Network.loadingFinished", (event) => (received += event.encodedDataLength));
    const started = Date.now();
    await page.goto(BASE + path, { waitUntil: "commit" });
    await content(page).waitFor({ timeout: 60000 });
    times.push(Date.now() - started);
    await page.waitForLoadState("networkidle");
    requests = count;
    bytes = received;
    await context.close();
  }
  console.log(name.padEnd(26), String(median(times)).padStart(9), String(requests).padStart(9), (bytes / 1024).toFixed(0).padStart(10));
}
await browser.close();

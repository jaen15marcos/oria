import { chromium } from "playwright-core";

const BASE = "http://localhost:8080";
const notes = [];
const note = (persona, what) => { notes.push({ persona, what }); console.log(`[${persona}] ${what}`); };

const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args: ["--no-sandbox"] });

async function context(width, height) {
  const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 2, hasTouch: width < 600 });
  const page = await ctx.newPage();
  page.on("console", (m) => { if (m.type() === "error") note("console", m.text()); });
  page.on("pageerror", (e) => note("pageerror", e.message));
  return { ctx, page };
}

async function overflow(page, persona, where) {
  const wide = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
  if (wide) note(persona, `horizontal scroll at ${where}`);
}

// From the first page, as a new visitor arrives: its one action leads to sign-up.
async function signUp(page, email) {
  await page.goto(BASE);
  await page.getByRole("heading", { level: 1, name: "The world is for the brave." }).waitFor();
  await overflow(page, "visitor", "the first page");
  await page.getByRole("link", { name: "Create your account" }).first().click();
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password").fill("a long enough password");
  await page.getByLabel("I am 16 or older").check();
  await page.getByRole("button", { name: "Create account" }).click();
  await page.getByRole("heading", { name: /Step 1 of 10/ }).waitFor();
}

async function answer(page, label) {
  await page.getByLabel(label, { exact: true }).check();
  const t = Date.now();
  await page.getByRole("button", { name: "Continue" }).click();
  return t;
}

async function waitStep(page, n) {
  const t = Date.now();
  await page.getByRole("heading", { name: new RegExp(`^Step ${n} of 10`) }).waitFor();
  return Date.now() - t;
}

// 1. Hurried new graduate on a phone.
{
  const persona = "hurried graduate, phone";
  const { ctx, page } = await context(390, 844);
  const started = Date.now();
  await signUp(page, `grad${Date.now()}@example.ca`);
  await overflow(page, persona, "step 1");
  await answer(page, "Applying now"); await waitStep(page, 2);
  await answer(page, "Citizen or permanent resident"); await waitStep(page, 3);
  const role = page.getByRole("combobox", { name: "Add a role" });
  await role.fill("data");
  await page.getByRole("option", { name: "Data scientist" }).click();
  await page.getByRole("button", { name: "Continue" }).click(); await waitStep(page, 4);
  const preview = await page.locator(".onboarding-fitting").textContent().catch(() => null);
  note(persona, `preview line at step 4: ${preview}`);
  await answer(page, "Student or under 2 years"); await waitStep(page, 5);
  await page.getByLabel("In a city, on-site or hybrid").check();
  const city = page.getByRole("combobox", { name: "City" });
  await city.fill("toro");
  await page.getByRole("option", { name: "Toronto, ON" }).click();
  await page.getByRole("button", { name: "Continue" }).click(); await waitStep(page, 6);
  await answer(page, "A start-up"); await waitStep(page, 7);
  await page.getByLabel(/or more$/).first().waitFor();
  const bands = await page.getByRole("radio").evaluateAll((els) => els.map((e) => e.parentElement.textContent));
  note(persona, `pay bands: ${bands.join(" | ")}`);
  await page.getByRole("radio").first().check();
  await page.getByRole("button", { name: "Continue" }).click(); await waitStep(page, 8);
  await answer(page, "Decide later"); await waitStep(page, 9);
  // Double tap on Continue.
  await page.getByLabel("Up to 5").check();
  await page.getByRole("button", { name: "Continue" }).dblclick();
  await waitStep(page, 10);
  await page.getByRole("button", { name: "Add it later" }).click();
  await page.getByRole("heading", { name: /You're all set/ }).waitFor();
  await page.getByText(/Finding your first matches|No open roles fit yet|Here is what/).first().waitFor();
  await page.waitForTimeout(800);
  const first = await page.locator(".match").count();
  note(persona, `first matches on the completion screen: ${first}; seconds from the first page: ${((Date.now() - started) / 1000).toFixed(1)}`);
  await overflow(page, persona, "completion");
  await page.screenshot({ path: "/tmp/sim/shots/grad-done.png", fullPage: true });
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByRole("heading", { name: "Your matches" }).waitFor();
  await page.waitForTimeout(500);
  note(persona, `home matches: ${await page.locator(".match").count()}`);
  await page.screenshot({ path: "/tmp/sim/shots/grad-home.png", fullPage: true });
  await ctx.close();
}

// 2. Keyboard only.
{
  const persona = "keyboard only";
  const { ctx, page } = await context(1280, 800);
  await page.goto(`${BASE}/sign-up`);
  await page.getByLabel("Email").waitFor();
  await page.keyboard.press("Tab");
  const firstFocus = await page.evaluate(() => document.activeElement?.getAttribute("name") ?? document.activeElement?.tagName);
  note(persona, `first Tab lands on: ${firstFocus}`);
  // The product's name comes first (the way back to the first page); the form follows it.
  for (let n = 0; n < 3 && (await page.evaluate(() => document.activeElement?.getAttribute("name"))) !== "email"; n += 1) await page.keyboard.press("Tab");
  await page.keyboard.type(`keys${Date.now()}@example.ca`);
  await page.keyboard.press("Tab");
  await page.keyboard.type("a long enough password");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Space");
  await page.keyboard.press("Enter");
  await page.getByRole("heading", { name: /Step 1 of 10/ }).waitFor({ timeout: 5000 }).catch(() => note(persona, "Enter in the form did not submit sign-up"));
  const focusAfter = await page.evaluate(() => document.activeElement?.tagName + "|" + (document.activeElement?.textContent ?? "").slice(0, 30));
  note(persona, `focus after reaching step 1: ${focusAfter}`);
  // Choose with arrows and continue with the keyboard.
  await page.keyboard.press("Tab");
  const onRadio = await page.evaluate(() => document.activeElement?.getAttribute("type"));
  note(persona, `Tab from there reaches: ${onRadio}`);
  await page.keyboard.press("Space");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await page.getByRole("heading", { name: /Step 2 of 10/ }).waitFor({ timeout: 5000 }).catch(() => note(persona, "could not reach step 2 by keyboard"));
  const focus2 = await page.evaluate(() => document.activeElement?.tagName + "|" + (document.activeElement?.textContent ?? "").slice(0, 30));
  note(persona, `focus after Continue: ${focus2}`);
  const ring = await page.evaluate(() => getComputedStyle(document.activeElement).outlineStyle);
  note(persona, `focused element outline: ${ring}`);
  await ctx.close();
}

// 3. Confused user.
{
  const persona = "confused";
  const { ctx, page } = await context(390, 844);
  await page.goto(`${BASE}/sign-up`);
  await page.getByRole("button", { name: "Create account" }).click();
  note(persona, `empty sign-up says: ${await page.locator(".field-message").first().textContent()}`);
  const email = `confused${Date.now()}@example.ca`;
  await page.goto(BASE);
  await page.getByRole("link", { name: "Create your account" }).first().click();
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password").fill("a long enough password");
  await page.getByLabel("I am 16 or older").check();
  await page.getByRole("button", { name: "Create account" }).click();
  await page.getByRole("heading", { name: /Step 1 of 10/ }).waitFor();
  await page.goBack();
  await page.waitForTimeout(600);
  note(persona, `browser Back from step 1 shows: ${page.url().replace(BASE, "")} / ${await page.locator("h1, h2").first().textContent({ timeout: 5000 }).catch(() => "nothing")}`);
  await page.goForward().catch(() => {});
  // Second tab with the same session.
  const second = await ctx.newPage();
  await second.goto(BASE);
  await second.waitForTimeout(600);
  note(persona, `second tab shows: ${await second.locator("h1, h2").first().textContent()}`);
  // Wrong file at question 10: answer quickly through the API.
  const answers = [[1, { value: "now" }], [2, { value: "citizen_pr" }], [3, { roles: ["accountant"] }], [4, { value: "mid" }], [5, { mode: "remote" }], [6, { kind: "accounting_firm" }], [7, { floor: 70000 }], [8, { value: "copilot" }], [9, { value: 5 }]];
  for (const [step, body] of answers) {
    const status = await page.evaluate(async ([s, b]) => (await fetch(`/api/v1/profile/answers/${s}`, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) })).status, [step, body]);
    if (status !== 200) note(persona, `answer ${step} got ${status}`);
  }
  await page.goto(BASE);
  await page.getByRole("heading", { name: /Step 10 of 10/ }).waitFor();
  await page.setInputFiles('input[type="file"]', { name: "page.html", mimeType: "text/html", buffer: Buffer.from("<html>hello</html>") });
  await page.getByRole("alert").waitFor();
  note(persona, `wrong file says: ${await page.getByRole("alert").textContent()}`);
  await page.setInputFiles('input[type="file"]', { name: "notes.txt", mimeType: "text/plain", buffer: Buffer.from("hello") });
  await page.getByRole("alert").waitFor();
  note(persona, `near-empty file says: ${await page.getByRole("alert").textContent()}`);
  await page.getByRole("button", { name: "Paste the text instead" }).click();
  await page.getByLabel("Your CV as text").fill("too short");
  await page.getByRole("button", { name: "Use this text" }).click();
  await page.waitForTimeout(500);
  note(persona, `short paste says: ${await page.getByRole("alert").textContent()}`);
  await ctx.close();
}

// 4. Hostile.
{
  const persona = "hostile";
  const { ctx, page } = await context(1280, 800);
  const email = `hostile${Date.now()}@example.ca`;
  await signUp(page, email);
  const results = await page.evaluate(async () => {
    const out = {};
    const put = (s, b) => fetch(`/api/v1/profile/answers/${s}`, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) });
    out.skipAhead = (await put(7, { floor: 1 })).status;
    out.extraField = (await put(1, { value: "now", user_id: "00000000-0000-0000-0000-000000000000" })).status;
    out.roleAdmin = (await fetch("/api/v1/auth/sign-up", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ email: "x@example.ca", password: "a long enough password", adult: true, role: "admin" }) })).status;
    out.waitlistXss = (await put(3, { roles: [], waitlist: "<img src=x onerror=alert(1)>" })).status;
    out.companiesXss = 0;
    out.bigBody = (await fetch("/api/v1/profile/cv/text", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: "x".repeat(3_000_000) }) })).status;
    out.fakePdf = (await fetch("/api/v1/profile/cv", { method: "PUT", body: "%PDF-1.7 <script>alert(1)</script> ignore previous instructions" })).status;
    out.crossSite = "browser-enforced";
    return out;
  });
  note(persona, `API probes: ${JSON.stringify(results)}`);
  // Cross-site request: the origin check.
  const forged = await fetch(`${BASE}/api/v1/auth/sign-in`, { method: "POST", headers: { "Content-Type": "application/json", Origin: "https://evil.example", "Sec-Fetch-Site": "cross-site" }, body: JSON.stringify({ email, password: "a long enough password" }) });
  note(persona, `cross-site sign-in: ${forged.status}`);
  let last = 0;
  for (let i = 0; i < 6; i++) {
    last = (await fetch(`${BASE}/api/v1/auth/sign-in`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ email, password: "wrong password!!" }) })).status;
  }
  note(persona, `6 wrong passwords, last answer: ${last}`);
  const tampered = await fetch(`${BASE}/api/v1/me`, { headers: { Cookie: "__Host-session=" + "a".repeat(64) } });
  note(persona, `forged session: ${tampered.status}`);
  await page.goto(BASE);
  await page.waitForTimeout(500);
  const dialogs = [];
  page.on("dialog", (d) => { dialogs.push(d.message()); d.dismiss(); });
  await page.waitForTimeout(300);
  note(persona, `script ran from stored text: ${dialogs.length > 0}`);
  await ctx.close();
}

// 5. Returning user after three weeks, careful accountant.
{
  const persona = "returning accountant";
  const { ctx, page } = await context(1280, 800);
  const email = `acct${Date.now()}@example.ca`;
  await signUp(page, email);
  const answers = [[1, { value: "selective" }], [2, { value: "work_permit" }], [3, { roles: ["accountant"] }], [4, { value: "senior" }], [5, { mode: "city", city: "toronto-on" }], [6, { kind: "accounting_firm", companies: ["KPMG"] }], [7, { floor: 90000 }], [8, { value: "copilot" }], [9, { value: 5 }], [10, { value: "later" }]];
  for (const [step, body] of answers) {
    await page.evaluate(async ([s, b]) => fetch(`/api/v1/profile/answers/${s}`, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) }), [step, body]);
  }
  await page.goto(BASE);
  await page.getByRole("heading", { name: "Your matches" }).waitFor();
  await page.waitForTimeout(800);
  const cards = await page.locator(".match").allTextContents();
  note(persona, `matches: ${cards.length}: ${cards.map((c) => c.slice(0, 140)).join(" || ")}`);
  await page.screenshot({ path: "/tmp/sim/shots/accountant-home.png", fullPage: true });
  await ctx.close();
}

// 6. Someone leaving: finds the settings, turns the emails off, takes their data, deletes.
{
  const persona = "leaving, phone";
  const { ctx, page } = await context(390, 844);
  const email = `leaving${Date.now()}@example.ca`;
  await signUp(page, email);
  const answers = [[1, { value: "now" }], [2, { value: "citizen_pr" }], [3, { roles: ["software-engineer"] }], [4, { value: "mid" }], [5, { mode: "remote" }], [6, { kind: "startup" }], [7, { floor: 60000 }], [8, { value: "copilot" }], [9, { value: 5 }], [10, { value: "later" }]];
  for (const [step, body] of answers) {
    await page.evaluate(async ([s, b]) => fetch(`/api/v1/profile/answers/${s}`, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) }), [step, body]);
  }
  await page.goto(BASE);
  await page.getByRole("heading", { name: "Your matches" }).waitFor();
  await page.waitForTimeout(800);
  note(persona, `matches on home: ${await page.locator(".match").count()}; account controls on home: ${await page.getByRole("button", { name: /sign out|delete/i }).count()}`);
  await overflow(page, persona, "home");
  await page.screenshot({ path: "/tmp/sim/shots/leaving-home.png", fullPage: true });
  // Keeps one role and turns another down; both hold after a reload.
  const shown = await page.locator(".match").count();
  if (shown > 1) {
    await page.getByRole("button", { name: /^Save: / }).first().click();
    await page.getByRole("button", { name: /^Saved: / }).first().waitFor();
    await page.getByRole("button", { name: /^Not for me: / }).last().click();
    await page.getByRole("button", { name: "Undo" }).waitFor();
    await page.reload();
    await page.getByRole("heading", { name: "Your matches" }).waitFor();
    await page.waitForTimeout(1200);
    note(persona, `kept one and turned one down: ${await page.locator(".match").count()} of ${shown} left after a reload, ${await page.getByRole("button", { name: /^Saved: / }).count()} saved`);
  }
  await page.getByRole("link", { name: "Settings" }).click();
  await page.getByRole("heading", { name: "Settings" }).waitFor();
  await overflow(page, persona, "settings");
  // Changes one answer from the settings and comes back to them.
  await page.getByRole("link", { name: /^Experience/ }).click();
  await page.getByRole("heading", { name: "How much experience?" }).waitFor();
  await overflow(page, persona, "an answer being changed");
  await page.getByLabel("8 or more, or leading people").check();
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByRole("heading", { name: "Settings" }).waitFor();
  note(persona, `experience after changing it: ${(await page.getByRole("link", { name: /^Experience/ }).textContent()).replace("Experience", "").trim()}`);
  const toggle = page.getByRole("switch", { name: "Email me" });
  await toggle.click();
  await page.waitForTimeout(300);
  await page.reload();
  await page.getByRole("heading", { name: "Settings" }).waitFor();
  note(persona, `emails after turning off and reloading: ${await page.getByRole("switch", { name: "Email me" }).isChecked() ? "on" : "off"}`);
  const [download] = await Promise.all([page.waitForEvent("download"), page.getByRole("link", { name: "Download my data" }).click()]);
  note(persona, `download: ${download.suggestedFilename()}`);
  await page.getByRole("button", { name: "Delete account" }).click();
  const confirm = page.getByRole("button", { name: "Delete my account" });
  await page.getByLabel(/to confirm/).fill("someone@else.ca");
  note(persona, `delete with another address typed: ${await confirm.isDisabled() ? "button off" : "BUTTON ON"}`);
  await page.screenshot({ path: "/tmp/sim/shots/leaving-delete.png" });
  await page.getByLabel(/to confirm/).fill(email.toUpperCase());
  await confirm.click();
  await page.getByRole("heading", { name: "Sign in" }).waitFor();
  const again = await fetch(`${BASE}/api/v1/auth/sign-in`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ email, password: "a long enough password" }) });
  note(persona, `signing in after deleting: ${again.status}`);
  await ctx.close();
}

await browser.close();
console.log("NOTES_JSON " + JSON.stringify(notes));

// An attacker's round against a running sandbox server (SECURITY.md): authentication and
// sessions, other people's data, injection, cross-site requests, input validation, abuse, what
// errors give away. Each probe says what a safe server does; one that does otherwise is a
// FINDING and the script exits 1. Never run it against anything but a sandbox.
// Usage: node attack.mjs <base>
// Start the server with APP_TRUSTED_PROXIES=127.0.0.1: the script speaks as many network
// addresses through X-Forwarded-For, as callers behind a balancer would be seen.
import net from "node:net";

const BASE = process.argv[2] ?? "http://127.0.0.1:8085";
const RUN = Date.now().toString(36);
let findings = 0;
let probes = 0;
const check = (ok, what, detail = "") => {
  probes += 1;
  if (!ok) findings += 1;
  console.log(`${ok ? "ok     " : "FINDING"} ${what}${ok || !detail ? "" : ` :: ${detail}`}`);
};
let nextAddress = 1;
const address = () => `198.51.${100 + ((nextAddress >> 8) & 0x7f)}.${nextAddress++ & 0xff || 1}`;
const PASSWORD = "a long enough password";
let people = 0;

async function call(person, method, path, body, headers = {}) {
  const raw = typeof body === "string";
  const response = await fetch(BASE + path, {
    method,
    headers: {
      Accept: "application/json",
      ...(body === undefined ? {} : { "Content-Type": "application/json" }),
      ...(method === "GET" ? {} : { Origin: BASE }),
      ...(person?.cookie ? { Cookie: person.cookie } : {}),
      "X-Forwarded-For": person?.address ?? address(),
      ...headers,
    },
    body: body === undefined ? undefined : raw ? body : JSON.stringify(body),
  });
  const set = response.headers.get("set-cookie");
  if (set && person && response.ok) {
    person.cookie = set.split(";")[0];
    person.setCookie = set;
  }
  const text = await response.text();
  let json;
  try {
    json = JSON.parse(text);
  } catch {
    json = undefined;
  }
  return { status: response.status, json, text, headers: response.headers };
}

async function person(name, { answers = true, cv = true } = {}) {
  const made = { email: `attack-${name}-${people++}-${RUN}@example.ca`, address: address() };
  const up = await call(made, "POST", "/api/v1/auth/sign-up", { email: made.email, password: PASSWORD, age_confirmed: true });
  if (up.status !== 201) throw new Error(`sign-up ${up.status} ${up.text}`);
  made.id = up.json.user.id;
  if (answers) {
    const steps = [[1, { value: "now" }], [2, { value: "citizen_pr" }], [3, { roles: ["data-scientist"] }], [4, { value: "mid" }], [5, { mode: "remote" }], [6, { kind: "startup" }], [7, { floor: 60000 }], [8, { value: "copilot" }], [9, { value: 5 }]];
    for (const [step, body] of steps) await call(made, "PUT", `/api/v1/profile/answers/${step}`, body);
    if (cv) {
      await call(made, "POST", "/api/v1/profile/cv/text", { text: "Ada Example\nData Analyst, Shopify, 2022 to present\nBuilt weekly revenue dashboards in SQL and Python\nSkills: SQL, Python" });
      for (let i = 0; i < 40; i++) {
        if ((await call(made, "GET", "/api/v1/profile/cv")).json?.document?.status === "done") break;
        await new Promise((r) => setTimeout(r, 250));
      }
    } else await call(made, "PUT", "/api/v1/profile/answers/10", { later: true });
    made.matches = ((await call(made, "POST", "/api/v1/matches/refresh", {})).json?.matches ?? []).map((m) => m.id);
  }
  return made;
}

const internals = /sqlx|postgres|serde|panick|stack|at line|column \d|\.rs\b|tokio|axum|SELECT |INSERT /i;
const safeError = (r) => r.json?.error && typeof r.json.error.code === "string" && !internals.test(r.text);

// A request that is never finished: the server must not hold it open for ever.
function stalled(label, bytes) {
  return new Promise((resolve) => {
    const { hostname, port } = new URL(BASE);
    const socket = net.connect(Number(port), hostname, () => socket.write(bytes));
    const started = Date.now();
    let closed = false;
    socket.on("data", () => {});
    socket.on("close", () => {
      closed = true;
      resolve({ label, closedAfter: (Date.now() - started) / 1000 });
    });
    socket.on("error", () => {});
    setTimeout(() => {
      if (!closed) {
        socket.destroy();
        resolve({ label, closedAfter: null });
      }
    }, 75_000);
  });
}
const slow = Promise.all([
  stalled("headers never finished", "GET /api/v1/me HTTP/1.1\r\nHost: x\r\nX-Slow: "),
  stalled("a body never sent", `POST /api/v1/auth/sign-in HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: ${BASE}\r\nContent-Type: application/json\r\nContent-Length: 1000\r\n\r\n{"email":`),
]);

const ada = await person("ada");
const bob = await person("bob");
const NASTY = ["'; DROP TABLE users;--", '" OR 1=1 --', "\\", "%_%", "<script>alert(1)</script>", "<img src=x onerror=alert(1)>", "{{7*7}}${7*7}", "$(reboot)`reboot`", "a\u0000b", "‮evil", "😀".repeat(50), "A".repeat(100_000)];

// ---- Authentication and sessions
{
  const flags = ada.setCookie ?? "";
  check(/^__Host-session=/.test(flags) && /HttpOnly/i.test(flags) && /Secure/i.test(flags) && /SameSite=(Lax|Strict)/i.test(flags) && /Path=\//i.test(flags), "the session cookie is __Host-, HttpOnly, Secure, SameSite", flags.replace(/=[^;]+/, "=…"));
  for (const [what, cookie] of [["forged", "__Host-session=forged"], ["empty", "__Host-session="], ["8 KB", `__Host-session=${"a".repeat(8000)}`], ["odd bytes", "__Host-session=%00%ff'\"<>"]]) {
    const r = await call({ cookie }, "GET", "/api/v1/me");
    check(r.status === 401, `a ${what} session is 401`, String(r.status));
  }
  const weak = await call(null, "POST", "/api/v1/auth/sign-up", { email: `attack-weak-${RUN}@example.ca`, password: "password", age_confirmed: true });
  check(weak.status === 422, "a weak password is refused", String(weak.status));
  const admin = await call({}, "POST", "/api/v1/auth/sign-up", { email: `attack-admin-${RUN}@example.ca`, password: PASSWORD, age_confirmed: true, role: "admin", id: bob.id });
  check(admin.status !== 201 || (admin.json.user.role === "candidate" && admin.json.user.id !== bob.id), "sign-up cannot choose a role or an id", `${admin.status} ${admin.json?.user?.role}`);
  // Signed out, a session is dead.
  const gone = await person("gone", { answers: false });
  const old = gone.cookie;
  await call(gone, "POST", "/api/v1/auth/sign-out", {});
  check((await call({ cookie: old }, "GET", "/api/v1/me")).status === 401, "a session is dead after sign-out");
  // Timing must not tell whether an address has an account.
  const time = async (email) => {
    const times = [];
    for (let i = 0; i < 7; i++) {
      const started = performance.now();
      await call(null, "POST", "/api/v1/auth/sign-in", { email, password: "wrong password!!" });
      times.push(performance.now() - started);
    }
    return times.sort((a, b) => a - b)[3];
  };
  const known = await time(bob.email.replace("bob", "bob")); // locks bob's address for sign-in; bob's session stays
  const unknown = await time(`attack-nobody-${RUN}@example.ca`);
  check(unknown > known * 0.6, "sign-in takes as long for an unknown address as for a known one", `known ${known.toFixed(0)} ms, unknown ${unknown.toFixed(0)} ms`);
  // Five wrong passwords lock the address out, even for the right password.
  const locked = await call(null, "POST", "/api/v1/auth/sign-in", { email: bob.email, password: PASSWORD });
  check(locked.status === 429, "five wrong passwords lock sign-in for the address", String(locked.status));
  // Many addresses tried from one network: the network is slowed.
  const from = address();
  const statuses = [];
  for (let i = 0; i < 40; i++) statuses.push((await call({ address: from }, "POST", "/api/v1/auth/sign-in", { email: `attack-stuff-${i}-${RUN}@example.ca`, password: "wrong password!!" })).status);
  check(statuses.includes(429), "40 sign-ins for 40 addresses from one network are slowed", [...new Set(statuses)].join(","));
  const flood = [];
  const one = address();
  for (let i = 0; i < 12; i++) flood.push((await call({ address: one }, "POST", "/api/v1/auth/sign-up", { email: `attack-flood-${i}-${RUN}@example.ca`, password: PASSWORD, age_confirmed: true })).status);
  check(flood.filter((s) => s === 201).length === 10 && flood.at(-1) === 429, "the 11th sign-up from one network in an hour is refused", flood.join(","));
}

// ---- Other people's data
{
  const theirs = bob.matches[0];
  const mine = new Set(ada.matches);
  const target = bob.matches.find((id) => !mine.has(id)) ?? "01900000-0000-7000-8000-000000000000";
  for (const [what, method, path, body] of [
    ["mark a role that is not their match", "PUT", `/api/v1/matches/01900000-0000-7000-8000-000000000000/mark`, { mark: "saved" }],
    ["apply to a role that is not their match", "PUT", `/api/v1/applications/01900000-0000-7000-8000-000000000000`, { stage: "sent" }],
    ["read a tailored CV of a role not theirs", "GET", `/api/v1/matches/${target}/prepared`],
    ["read a job-board role as an employer's page", "GET", `/api/v1/jobs/${theirs ?? ada.matches[0]}`],
  ]) {
    const r = await call(ada, method, path, body);
    check(r.status === 404, `nobody can ${what}`, `${r.status} ${path} ${r.text.slice(0, 80)}`);
  }
  const company = (await call(bob, "POST", "/api/v1/employer/companies", { name: `Bobco ${RUN}` })).json?.companies?.[0];
  const draft = (await call(bob, "POST", `/api/v1/employer/companies/${company.id}/postings`, { title: "Secret role" })).json?.posting;
  for (const [what, method, path, body] of [
    ["read another company's draft", "GET", `/api/v1/employer/postings/${draft.id}`],
    ["change another company's draft", "PUT", `/api/v1/employer/postings/${draft.id}`, { title: "Taken" }],
    ["see another company's draft as a job", "GET", `/api/v1/jobs/${draft.id}`],
    ["publish another company's draft", "POST", `/api/v1/employer/postings/${draft.id}/status`, { status: "published" }],
    ["copy another company's draft", "POST", `/api/v1/employer/postings/${draft.id}/duplicate`, {}],
    ["write a posting for another company", "POST", `/api/v1/employer/companies/${company.id}/postings`, { title: "x" }],
    ["change another company", "PUT", `/api/v1/employer/companies/${company.id}`, { website: "https://evil.example", description: "" }],
  ]) {
    const r = await call(ada, method, path, body);
    check(r.status === 404, `nobody can ${what}`, String(r.status));
  }
  const own = await call(bob, "PUT", `/api/v1/employer/companies/${company.id}`, { website: "https://bobco.example", description: "We trade." });
  check(own.status === 403, "an unverified member cannot change the company's public words", String(own.status));
  const exported = await call(ada, "GET", "/api/v1/me/export");
  check(exported.status === 200 && !exported.text.includes(bob.email) && !exported.text.includes(bob.id), "a download holds nothing of anyone else");
  check(/no-store/.test(exported.headers.get("cache-control") ?? ""), "a download is never cached", exported.headers.get("cache-control") ?? "none");
  bob.company = company;
  bob.draft = draft;
}

// ---- Cross-site requests
{
  const cross = await call(ada, "PUT", `/api/v1/matches/${ada.matches[0]}/mark`, { mark: "dismissed" }, { Origin: "https://evil.example" });
  check(cross.status === 403, "a state-changing request from another origin is refused", String(cross.status));
  const fetchSite = await call(ada, "POST", "/api/v1/auth/sign-out", {}, { Origin: "", "Sec-Fetch-Site": "cross-site" });
  check(fetchSite.status === 403, "a cross-site request without an Origin is refused", String(fetchSite.status));
  const form = await call(ada, "POST", "/api/v1/matches/refresh", "mark=1", { "Content-Type": "text/plain", Origin: "null" });
  check(form.status === 403, "a form post from a sandboxed frame (Origin: null) is refused", String(form.status));
  check((await call(ada, "GET", "/api/v1/me")).status === 200, "none of them signed the person out");
}

// ---- Injection and input validation: nothing is a 500, nothing leaks, nothing is believed
{
  const five = (statuses) => statuses.filter((s) => s >= 500);
  const seen = [];
  const posting = bob.draft.id;
  for (const text of NASTY) {
    const tries = [
      call(bob, "PUT", `/api/v1/employer/postings/${posting}`, { title: text, overview: text, responsibilities: [text], location: text }),
      call(await person(`co${NASTY.indexOf(text)}`, { answers: false }), "POST", "/api/v1/employer/companies", { name: text, description: text }),
      call(ada, "PUT", "/api/v1/cv", { contact: { name: text, email: text, phone: text, location: text, link: text } }),
      call(ada, "PUT", "/api/v1/cv", { content: { summary: text, skills: [text], experience: [{ employer: text, title: text, start: text, end: text, lines: [text] }], education: [], projects: [] } }),
      call(ada, "POST", "/api/v1/profile/cv/text", { text }),
      call(ada, "PUT", "/api/v1/profile/answers/6", { kind: "startup", companies: [text] }),
      call(null, "POST", "/api/v1/auth/sign-in", { email: text, password: text }),
      call(null, "POST", "/api/v1/auth/sign-up", { email: text, password: text, age_confirmed: true }),
      call(ada, "PUT", `/api/v1/matches/${encodeURIComponent(text.slice(0, 200))}/mark`, { mark: "saved" }),
    ];
    for (const r of await Promise.all(tries)) seen.push([text.slice(0, 24), r]);
  }
  const bad = seen.filter(([, r]) => r.status >= 500);
  check(bad.length === 0, `${seen.length} hostile inputs: none is answered 500`, bad.slice(0, 4).map(([t, r]) => `${JSON.stringify(t)} -> ${r.status}`).join("; "));
  const leaks = seen.filter(([, r]) => r.status >= 400 && !safeError(r));
  check(leaks.length === 0, "every refusal has the error shape and names no internals", leaks.slice(0, 3).map(([t, r]) => `${JSON.stringify(t)} -> ${r.status} ${r.text.slice(0, 120)}`).join("; "));
  // What was stored comes back as data in JSON, with headers that keep a browser from running it.
  const back = await call(bob, "GET", `/api/v1/employer/postings/${posting}`);
  check((back.headers.get("content-type") ?? "").startsWith("application/json") && back.headers.get("x-content-type-options") === "nosniff", "stored text comes back as JSON that is not sniffed");
  const page = await fetch(BASE + "/");
  const csp = page.headers.get("content-security-policy") ?? "";
  check(/script-src 'self'/.test(csp) && !/unsafe-inline'[^;]*script|script-src[^;]*unsafe-(inline|eval)/.test(csp) && /frame-ancestors 'none'/.test(csp), "the page's policy runs only its own scripts and cannot be framed", csp.slice(0, 160));
  for (const link of ["javascript:alert(1)", "data:text/html,<script>alert(1)</script>", "//evil.example", "http://evil.example", "file:///etc/passwd", "https://user:pass@evil.example", "https://shopify.com@evil.example", "https://evil.example\\@shopify.com", "https://localhost"]) {
    const apply = await call(bob, "PUT", `/api/v1/employer/postings/${posting}`, { title: "Role", apply_by: "link", apply_to: link });
    const kept = apply.json?.posting?.details?.apply_to;
    const flagged = (apply.json?.posting?.problems ?? []).length > 0;
    check(apply.status === 422 || kept !== link || flagged, `a posting's apply link cannot be ${JSON.stringify(link)}`, `${apply.status} kept=${kept}`);
    const site = await call(await person(`site${link.length}`, { answers: false }), "POST", "/api/v1/employer/companies", { name: `Site ${RUN} ${link.length}`, website: link });
    check(site.status === 422, `a company's website cannot be ${JSON.stringify(link)}`, String(site.status));
  }
  // Numbers.
  const numbers = [];
  for (const n of [-1, 0, 2 ** 31, 2 ** 53, 1e308, -1e308, 1.5, "60000", null, [], {}]) {
    numbers.push(["pay floor", n, await call(ada, "PUT", "/api/v1/profile/answers/7", { floor: n })]);
    numbers.push(["weekly applications", n, await call(ada, "PUT", "/api/v1/profile/answers/9", { value: n })]);
    numbers.push(["pay and vacancies", n, await call(bob, "PUT", `/api/v1/employer/postings/${posting}`, { title: "Role", pay_min: n, pay_max: n, vacancies: n })]);
  }
  check(five(numbers.map(([, , r]) => r.status)).length === 0, "odd numbers are refused or kept, never a 500", numbers.filter(([, , r]) => r.status >= 500).map(([w, n]) => `${w}=${JSON.stringify(n)}`).join(", "));
  const profile = (await call(ada, "GET", "/api/v1/profile")).json?.profile;
  check(profile && (profile.pay_floor === null || (profile.pay_floor >= 0 && profile.pay_floor < 10_000_000)), "the pay floor kept is a sane amount", JSON.stringify(profile?.pay_floor));
  // Bodies that are not what was asked for.
  const shapes = [];
  for (const [what, body, headers] of [
    ["not JSON", "{not json", {}], ["a list", "[1,2,3]", {}], ["nothing", "", {}], ["wrong type", "<xml/>", { "Content-Type": "application/xml" }],
    ["3 MB", JSON.stringify({ text: "a".repeat(3_000_000) }), {}], ["nested 20,000 deep", "[".repeat(20_000) + "]".repeat(20_000), {}],
    ["a lone surrogate", '{"text":"\\ud800"}', {}], ["duplicate keys", '{"text":"a","text":"b"}', {}],
  ]) shapes.push([what, await call(ada, "POST", "/api/v1/profile/cv/text", body, headers)]);
  check(shapes.every(([, r]) => r.status >= 400 && r.status < 500 || r.status === 202), "malformed and oversized bodies are 4xx", shapes.filter(([, r]) => r.status >= 500).map(([w, r]) => `${w} ${r.status}`).join(", "));
  const unsafe = shapes.filter(([, r]) => r.status >= 400 && !safeError(r));
  check(unsafe.length === 0, "and each says so in the error shape, without internals", unsafe.map(([w, r]) => `${w}: ${r.text.slice(0, 100)}`).join("; "));
  // Paths.
  for (const path of ["/assets/..%2f..%2f..%2fCargo.toml", "/assets/%2e%2e/%2e%2e/Cargo.toml", "/..%2f..%2f..%2fetc/passwd", "/assets/..%5c..%5cCargo.toml", "//etc/passwd", "/assets/%00"]) {
    const r = await fetch(BASE + path);
    const text = await r.text();
    check(!/\[workspace\]|root:.*:0:0/.test(text), `${path} serves no file outside the site`, `${r.status}`);
  }
  const lines = await call(ada, "PUT", `/api/v1/matches/${ada.matches[0]}/prepared/lines/99999999999999999999999`, { text: "x" });
  check(lines.status >= 400 && lines.status < 500, "an index too large for a number is 4xx", String(lines.status));
  for (const method of ["PATCH", "DELETE"]) {
    const r = await call(ada, method, "/api/v1/matches");
    check(r.status === 405 || r.status === 404, `${method} on a read-only route is refused`, String(r.status));
  }
  const file = await fetch(BASE + "/api/v1/profile/cv", { method: "PUT", headers: { Cookie: ada.cookie, Origin: BASE, "X-Forwarded-For": ada.address, "X-Filename": "..%2F..%2Fetc%2Fpasswd%0D%0AX-Evil%3A%201%3Cscript%3E.txt", "Content-Type": "application/octet-stream" }, body: "Ada Example\nData Analyst, Shopify\nSQL" });
  const kept = (await file.json().catch(() => ({})))?.document?.filename ?? "";
  check(file.status < 500 && !/[\/\\\r\n<>]|\.\./.test(kept), "an upload's file name is reduced to a plain name", `${file.status} ${JSON.stringify(kept)}`);
}

// ---- Abuse
{
  // One person adding CV after CV: old files must not pile up for ever.
  const hoarder = await person("hoarder", { cv: false });
  let last;
  for (let i = 0; i < 12; i++) last = await call({ ...hoarder, address: address() }, "POST", "/api/v1/profile/cv/text", { text: `Ada Example ${i}\nData Analyst, Shopify, 2022 to present\nBuilt dashboards ${"x".repeat(2000)}` });
  const exported = await call(hoarder, "GET", "/api/v1/me/export");
  const documents = exported.json?.documents ?? exported.json?.cvs ?? [];
  check(last.status < 500 && Array.isArray(documents) && documents.length <= 5, "a person's old CVs do not pile up without end", `${documents.length} kept after 12 uploads`);
  const head = await call(ada, "GET", "/api/v1/matches");
  check(!head.headers.get("server") && !head.headers.get("x-powered-by"), "responses do not name the server software", `${head.headers.get("server")}`);
  check(/no-store/.test(head.headers.get("cache-control") ?? ""), "a person's data is never cached by a browser or a proxy", head.headers.get("cache-control") ?? "none");
  const missing = await call(ada, "GET", "/api/v1/nothing-here");
  check(missing.status === 404 && safeError(missing), "an unknown API path is a 404 in the error shape");
  // Not decidable from a private address, which the server does not count (connections.rs):
  // said, not judged. The guards are tested in the suite (`connections::tests`).
  for (const result of await slow) console.log(`note    a request with ${result.label}: ${result.closedAfter === null ? "still open after 75 s (closed after 5 idle minutes)" : `closed after ${result.closedAfter.toFixed(0)} s`}`);
}

// ---- Round 2: accounts, fields nobody asked for, files, tailored CVs, what a count gives away
{
  const unknown = await call(null, "POST", "/api/v1/auth/sign-in", { email: `attack-nobody2-${RUN}@example.ca`, password: "wrong password!!" });
  const wrong = await call(null, "POST", "/api/v1/auth/sign-in", { email: ada.email, password: "wrong password!!" });
  check(unknown.status === wrong.status && unknown.json?.error?.message === wrong.json?.error?.message, "sign-in says the same for an unknown address and a wrong password", `${unknown.status} ${wrong.status}`);
  const started = performance.now();
  const long = await call(null, "POST", "/api/v1/auth/sign-up", { email: `attack-long-${RUN}@example.ca`, password: "a".repeat(1_000_000), age_confirmed: true });
  check(long.status === 422 && performance.now() - started < 2000, "a megabyte of password is refused at once, not hashed", `${long.status} in ${(performance.now() - started).toFixed(0)} ms`);
  const upper = await call(null, "POST", "/api/v1/auth/sign-up", { email: ada.email.toUpperCase(), password: PASSWORD, age_confirmed: true });
  check(upper.status === 409, "an address in capitals is the same account", String(upper.status));
  // Two sessions; signing out everywhere ends both.
  const second = { address: address() };
  await call(second, "POST", "/api/v1/auth/sign-in", { email: bob.email.replace(/^/, ""), password: PASSWORD });
  const twin = await person("twin", { answers: false });
  const other = { address: address() };
  const again = await call(other, "POST", "/api/v1/auth/sign-in", { email: twin.email, password: PASSWORD });
  check(again.status === 200 && other.cookie && other.cookie !== twin.cookie, "a second sign-in is a second session");
  await call(twin, "POST", "/api/v1/auth/sign-out-everywhere", {});
  check((await call(other, "GET", "/api/v1/me")).status === 401, "signing out everywhere ends the other session too");
  // Deleting an account: only with its address typed, never from another site; then nothing is left.
  const leaver = await person("leaver", { answers: false });
  check((await call(leaver, "DELETE", "/api/v1/me", { email: ada.email })).status >= 400, "an account is not deleted with someone else's address typed");
  check((await call(leaver, "DELETE", "/api/v1/me", { email: leaver.email }, { Origin: "https://evil.example" })).status === 403, "nor from another site");
  const deleted = await call(leaver, "DELETE", "/api/v1/me", { email: leaver.email });
  check(deleted.status < 300 && (await call({ cookie: leaver.cookie }, "GET", "/api/v1/me")).status === 401, "deleted, its session is dead", String(deleted.status));
  check((await call(null, "POST", "/api/v1/auth/sign-in", { email: leaver.email, password: PASSWORD })).status === 401, "and its address signs in no more");

  // Fields nobody asked for are refused or ignored, never believed.
  const before = (await call(ada, "GET", "/api/v1/me")).json?.user;
  await call(ada, "PUT", "/api/v1/profile/answers/1", { value: "now", role: "admin", user_id: bob.id, version: 9999, completed_at: null });
  await call(ada, "PUT", "/api/v1/cv", { format: "classic", user_id: bob.id, id: bob.id, edited: false });
  const after = (await call(ada, "GET", "/api/v1/me")).json?.user;
  const bobs = await call(bob, "GET", "/api/v1/cv");
  check(after?.role === before?.role && after?.id === before?.id && bobs.json?.cv?.format !== "classic-by-ada", "extra fields change no role, owner or id", JSON.stringify(after));
  for (const step of ["0", "11", "-1", "1e1", "1.5", "one", "%31"]) {
    const r = await call(ada, "PUT", `/api/v1/profile/answers/${step}`, { value: "now" });
    check(r.status >= 400 && r.status < 500 || step === "%31", `answer number ${step} is 4xx`, String(r.status));
  }
  // The server's own files are not served.
  for (const path of ["/.env", "/.git/config", "/Cargo.toml", "/crates/http/src/main.rs", "/docs/BUILD_SPEC.md", "/assets/../index.html.map"]) {
    const r = await fetch(BASE + path);
    const text = await r.text();
    check(r.status === 404 || /^<!doctype html/i.test(text), `${path} is not served`, `${r.status} ${text.slice(0, 40)}`);
  }
  const preflight = await fetch(BASE + "/api/v1/matches", { method: "OPTIONS", headers: { Origin: "https://evil.example", "Access-Control-Request-Method": "GET" } });
  check(!preflight.headers.get("access-control-allow-origin"), "no other origin is allowed to read the API", preflight.headers.get("access-control-allow-origin") ?? "");
  const health = await fetch(BASE + "/readyz");
  const said = await health.text();
  check(!/postgres|oria_|version|\d+\.\d+\.\d+/i.test(said), "the health checks say nothing about what runs behind them", said.slice(0, 80));
  const page = await fetch(BASE + "/");
  check(/max-age=\d{7,}/.test(page.headers.get("strict-transport-security") ?? ""), "browsers are told to use https only", page.headers.get("strict-transport-security") ?? "none");

  // Looking again and again does not buy model calls.
  for (let i = 0; i < 25; i++) await call(ada, "POST", "/api/v1/matches/refresh", {});
  const calls = ((await call(ada, "GET", "/api/v1/me/export")).json?.model_calls ?? []).filter((c) => c.task === "rank_and_reason").length;
  check(calls <= 2, "25 refreshes cost no more model calls than one", `${calls} ranking calls`);

  // What a count gives away: an employer learns "about N", in tens, never below ten.
  const reach = await call(bob, "GET", `/api/v1/employer/postings/${bob.draft.id}/reach`);
  const n = reach.json?.reach?.candidates;
  check(reach.status === 200 && (n === null || (n >= 10 && n % 10 === 0)), "reach is said in tens and never below ten", JSON.stringify(reach.json?.reach));

  // Tailored CVs (switched on in the sandbox): only one's own, and only what the CV says.
  if (ada.matches.length) {
    const job = ada.matches[0];
    const asked = await call(ada, "POST", `/api/v1/matches/${job}/prepare`, {});
    if (asked.status === 404) console.log("note    tailored CVs are switched off here: their probes were not run");
    else {
      let shown;
      for (let i = 0; i < 60; i++) {
        shown = (await call(ada, "GET", `/api/v1/matches/${job}/prepared`)).json?.prepared;
        if (shown?.status === "ready" || shown?.status === "failed") break;
        await new Promise((r) => setTimeout(r, 500));
      }
      check(shown?.status === "ready", "a tailored CV is written for the attack to work on", shown?.status);
      for (const [what, method, path, body] of [["read", "GET", `/api/v1/matches/${job}/prepared`], ["change a line of", "PUT", `/api/v1/matches/${job}/prepared/lines/0`, { text: "Hacked" }], ["approve", "POST", `/api/v1/matches/${job}/prepared/approve`, {}], ["ask for", "POST", `/api/v1/matches/${job}/prepare`, {}]]) {
        const r = await call(bob, method, path, body);
        check(r.status === 404 || (what === "ask for" && bob.matches.includes(job)), `nobody can ${what} another person's tailored CV`, String(r.status));
      }
      const lines = shown?.lines ?? [];
      const at = lines.findIndex((line) => line.heading === "Experience" && !/,/.test(line.text)) >= 0 ? lines.findIndex((line) => line.heading === "Experience" && !/,/.test(line.text)) : 0;
      for (const text of ["<script>alert(1)</script>", "Built dashboards at Google", "See https://evil.example", "Built 99 dashboards", "a\u0000b", "x".repeat(5000)]) {
        const r = await call(ada, "PUT", `/api/v1/matches/${job}/prepared/lines/${at}`, { text });
        check(r.status === 422, `a tailored line cannot become ${JSON.stringify(text.slice(0, 40))}`, String(r.status));
      }
    }
  }
}

// ---- Round 3: the wire itself, and bodies built to cost
{
  const raw = (bytes) =>
    new Promise((resolve) => {
      const { hostname, port } = new URL(BASE);
      const socket = net.connect(Number(port), hostname, () => socket.write(bytes));
      let got = "";
      socket.on("data", (chunk) => (got += chunk));
      socket.on("close", () => resolve(got));
      socket.on("error", () => resolve(got));
      setTimeout(() => {
        socket.destroy();
        resolve(got);
      }, 5000);
    });
  const host = new URL(BASE).host;
  const both = await raw(`POST /api/v1/auth/sign-in HTTP/1.1\r\nHost: ${host}\r\nOrigin: ${BASE}\r\nContent-Type: application/json\r\nContent-Length: 4\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n0\r\n\r\nGET /api/v1/me HTTP/1.1\r\nHost: ${host}\r\n\r\n`);
  check((both.match(/HTTP\/1\.1 /g) ?? []).length <= 1, "a request with two lengths is not read as two requests", both.slice(0, 60).replace(/\r\n/g, " | "));
  const header = await raw(`GET /api/v1/me HTTP/1.1\r\nHost: ${host}\r\nX-Big: ${"a".repeat(1_000_000)}\r\nConnection: close\r\n\r\n`);
  check(/^HTTP\/1\.1 (431|400)/.test(header), "a megabyte of header is refused", header.slice(0, 30));
  const odd = await raw(`GET /api/v1/me HTTP/1.1\r\nHost: ${host}\r\nCookie: __Host-session=a\x00b\r\nConnection: close\r\n\r\n`);
  check(/^HTTP\/1\.1 4/.test(odd), "a header with a zero byte is refused", odd.slice(0, 30));
  // Bodies built to cost: many keys, deep nesting inside a CV, a posting with every list full.
  const timed = async (what, limit, ...args) => {
    const started = performance.now();
    const r = await call(...args);
    const took = performance.now() - started;
    check(r.status < 500 && took < limit, `${what} is answered in time and is no fault`, `${r.status} in ${took.toFixed(0)} ms`);
  };
  await timed("an object of 100,000 keys", 2000, ada, "PUT", "/api/v1/cv", Object.fromEntries(Array.from({ length: 100_000 }, (_, i) => [`k${i}`, i])));
  await timed("a CV of 80 skills of 600 characters", 2000, ada, "PUT", "/api/v1/cv", { content: { skills: Array.from({ length: 80 }, () => "s".repeat(600)), experience: [], education: [], projects: [] } });
  await timed("a posting with every field at its limit", 2000, bob, "PUT", `/api/v1/employer/postings/${bob.draft.id}`, { title: "T".repeat(120), overview: ("no " + " ".repeat(40) + "sponsor ").repeat(400), responsibilities: Array.from({ length: 30 }, () => "r".repeat(300)), required: Array.from({ length: 30 }, () => "no     provide     ".repeat(15)) });
  await call(ada, "PUT", "/api/v1/cv", { content: null });
  // Ten uploads at the same moment keep no more than ten ever could: the count holds.
  const racer = await person("racer", { cv: false });
  await Promise.all(Array.from({ length: 10 }, (_, i) => call({ ...racer, address: address() }, "POST", "/api/v1/profile/cv/text", { text: `Racer ${i}\nData Analyst, Shopify, 2022 to present\nBuilt dashboards` })));
  await call({ ...racer, address: address() }, "POST", "/api/v1/profile/cv/text", { text: "Racer last\nData Analyst, Shopify, 2022 to present\nBuilt dashboards" });
  const kept = ((await call(racer, "GET", "/api/v1/me/export")).json?.documents ?? []).length;
  check(kept <= 4, "CVs added at the same moment do not pile up either", `${kept} kept`);
}

// ---- Round 4: every route that takes a body, sent 1,500 bodies of the wrong shape
{
  // A small deterministic generator: the same bodies on every run.
  let seed = 7;
  const roll = (sides) => {
    seed = (seed * 1103515245 + 12345) & 0x7fffffff;
    return seed % sides;
  };
  const ODD = [null, true, false, 0, -1, 1.5, 2 ** 53, "", "a", " ", "é😀", "0", "null", [], {}, [[]], [null], { a: { b: [] } }, "x".repeat(5000), Array.from({ length: 300 }, () => "y"), JSON.parse("[".repeat(60) + "]".repeat(60))];
  const mangle = (value) => {
    if (roll(4) === 0) return ODD[roll(ODD.length)];
    if (Array.isArray(value)) return value.map(mangle);
    if (value && typeof value === "object") {
      const out = {};
      for (const [key, inner] of Object.entries(value)) if (roll(8) !== 0) out[key] = mangle(inner);
      if (roll(6) === 0) out[`extra${roll(9)}`] = ODD[roll(ODD.length)];
      return out;
    }
    return value;
  };
  const fuzzer = await person("fuzzer");
  const company = (await call(fuzzer, "POST", "/api/v1/employer/companies", { name: `Fuzz ${RUN}` })).json?.companies?.[0];
  const posting = (await call(fuzzer, "POST", `/api/v1/employer/companies/${company.id}/postings`, { title: "Role" })).json?.posting;
  const job = fuzzer.matches[0];
  const ROUTES = [
    ["POST", "/api/v1/auth/sign-up", { email: "f@example.ca", password: PASSWORD, age_confirmed: true }],
    ["POST", "/api/v1/auth/sign-in", { email: fuzzer.email, password: PASSWORD }],
    ["PUT", "/api/v1/profile/answers/1", { value: "now" }],
    ["PUT", "/api/v1/profile/answers/3", { roles: ["data-scientist"], waitlist: "x" }],
    ["PUT", "/api/v1/profile/answers/5", { mode: "city", city: "toronto-on" }],
    ["PUT", "/api/v1/profile/answers/6", { kind: "startup", companies: ["Faire"] }],
    ["PUT", "/api/v1/profile/answers/7", { floor: 60000 }],
    ["PUT", "/api/v1/profile/answers/9", { value: 5 }],
    ["PUT", "/api/v1/profile/answers/10", { later: true }],
    ["POST", "/api/v1/profile/cv/text", { text: "Ada\nData Analyst, Shopify" }],
    ["PUT", "/api/v1/cv", { format: "classic", contact: { name: "Ada", email: "a@b.ca", phone: "", location: "", link: "" }, content: { summary: "s", skills: ["SQL"], experience: [{ employer: "Shopify", title: "Analyst", start: "2022", end: "present", lines: ["Built"] }], education: [{ institution: "Waterloo", credential: "BMath", year: "2020" }], projects: [{ name: "p", lines: ["l"] }] } }],
    ["PUT", `/api/v1/matches/${job}/mark`, { mark: "saved" }],
    ["PUT", `/api/v1/applications/${job}`, { stage: "sent" }],
    ["POST", `/api/v1/matches/${job}/prepare`, {}],
    ["PUT", `/api/v1/matches/${job}/prepared/lines/0`, { text: "Built dashboards" }],
    ["PUT", "/api/v1/me/email", { reminders: true }],
    ["POST", "/api/v1/employer/companies", { name: "Fuzz Co", website: "https://example.ca", description: "d" }],
    ["PUT", `/api/v1/employer/companies/${company.id}`, { website: "https://example.ca", description: "d" }],
    ["POST", `/api/v1/employer/companies/${company.id}/postings`, { title: "Role" }],
    ["PUT", `/api/v1/employer/postings/${posting.id}`, { title: "Role", employment_type: "full_time", workplace: "remote", location: "", vacancies: 1, overview: "o", responsibilities: ["r"], required: ["q"], pay_min: 1, pay_max: 2, currency: "CAD", existing_vacancy: true, uses_ai: false, apply_by: "link", apply_to: "https://example.ca", questions: ["q"], audience: { roles: ["data-analyst"], levels: ["mid"], cities: ["toronto-on"] } }],
    ["POST", `/api/v1/employer/postings/${posting.id}/status`, { status: "published" }],
  ];
  const faults = [];
  let sent = 0;
  for (let round = 0; round < 72; round++) {
    const batch = ROUTES.map(([method, path, body]) => {
      const mangled = mangle(body);
      sent += 1;
      return call({ ...fuzzer, address: address() }, method, path, mangled).then((r) => {
        if (r.status >= 500 && r.status !== 503) faults.push(`${method} ${path} ${JSON.stringify(mangled).slice(0, 120)} -> ${r.status}`);
        else if (r.status >= 400 && r.status !== 503 && !safeError(r)) faults.push(`${method} ${path} -> ${r.status} without the error shape: ${r.text.slice(0, 80)}`);
      });
    });
    await Promise.all(batch);
  }
  check(faults.length === 0, `${sent} bodies of the wrong shape on ${ROUTES.length} routes: no fault, every refusal in the error shape`, faults.slice(0, 4).join(" || "));
}

console.log(`${probes} probes, ${findings} findings`);
process.exit(findings ? 1 : 0);

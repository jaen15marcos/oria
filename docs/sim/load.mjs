// Many people using oria at the same time, against a running server: what each endpoint
// answers, how fast, and whether anyone ever sees someone else's data.
//
//   node docs/sim/load.mjs [--base http://127.0.0.1:8080] [--users 100] [--seconds 60]
//                          [--concurrency 50] [--signups 20]
//
// `--base` can name several instances, separated by commas: each request goes to one of
// them at random, as a balancer would send it, so a person's session is used on all of them.
//
// Each simulated person signs up, answers the questions, adds a CV as text (the server reads
// it with whatever model it is set up with: run the stand-in model of docs/sim for a test),
// and then, until the time is up, does what a person does: looks at their matches, keeps or
// turns down a role, says they applied and moves the stage, picks a CV format and edits
// their details, and now and then acts for a company and writes a role. Every answer is
// checked against what that person did, so a mix-up between people is counted, not just a
// failure. `--signups` bounds how many sign-ups run at once (each hashes a password).
//
// Prints one line per endpoint (count, statuses, p50/p95/p99/max in ms) and the totals, and
// exits 1 when any request failed with a 5xx, timed out, or answered with someone else's data.

const arg = (name, fallback) => {
  const at = process.argv.indexOf(`--${name}`);
  return at === -1 ? fallback : process.argv[at + 1];
};
const BASES = arg("base", "http://127.0.0.1:8080").split(",");
const BASE = BASES.join(" and ");
const USERS = Number(arg("users", 100));
const SECONDS = Number(arg("seconds", 60));
const CONCURRENCY = Number(arg("concurrency", 50));
const SIGNUPS = Number(arg("signups", 20));
const TIMEOUT_MS = Number(arg("timeout", 15000));
const RUN = Date.now().toString(36);

const stats = new Map(); // endpoint -> { times: [], statuses: Map }
const problems = []; // { kind, what }: the first 400, to show
const tally = { failure: 0, isolation: 0, unexpected: 0 }; // every one, to decide the exit code
const note = (kind, what) => {
  tally[kind] += 1;
  if (problems.length < 400) problems.push({ kind, what });
};

function record(endpoint, ms, status) {
  let entry = stats.get(endpoint);
  if (!entry) stats.set(endpoint, (entry = { times: [], statuses: new Map() }));
  entry.times.push(ms);
  entry.statuses.set(status, (entry.statuses.get(status) ?? 0) + 1);
}

/** One request as one person: the cookie they hold, the headers a browser sends. */
async function call(person, method, path, body, endpoint, expected = [200]) {
  const started = performance.now();
  let status = "timeout";
  let json;
  const base = BASES[Math.floor(Math.random() * BASES.length)];
  try {
    const response = await fetch(base + path, {
      method,
      headers: {
        Accept: "application/json",
        ...(body === undefined ? {} : { "Content-Type": "application/json" }),
        ...(method === "GET" ? {} : { Origin: base }),
        ...(person?.cookie ? { Cookie: person.cookie } : {}),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
    status = response.status;
    const set = response.headers.get("set-cookie");
    if (set && person) person.cookie = set.split(";")[0];
    const text = await response.text();
    json = text ? JSON.parse(text) : undefined;
  } catch (error) {
    status = error.name === "TimeoutError" ? "timeout" : "network";
  }
  record(endpoint ?? `${method} ${path}`, performance.now() - started, status);
  if (!expected.includes(status) && status !== 503) {
    note(
      typeof status === "number" && status < 500 ? "unexpected" : "failure",
      `${endpoint ?? path} answered ${status}${json?.error ? ` (${json.error.code})` : ""}`,
    );
  }
  return { status, json };
}

/** Runs `work` for each item, at most `limit` at a time. */
async function pool(items, limit, work) {
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(limit, items.length) }, async () => {
      while (next < items.length) await work(items[next++]);
    }),
  );
}

const ROLES = ["software-engineer", "data-analyst", "data-scientist", "web-developer"];
const CV = (n) =>
  `Person ${n}\nData Analyst, Shopify, 2022 to present\nBuilt weekly revenue dashboards in SQL and Python\nEducation: BMath, University of Waterloo, 2020\nSkills: SQL, Python, <img src=x onerror=alert(1)>`;

async function onboard(person) {
  const answers = [
    [1, { value: "now" }],
    [2, { value: "citizen_pr" }],
    [3, { roles: [ROLES[person.n % ROLES.length], "data-analyst"] }],
    [4, { value: "mid" }],
    [5, { mode: "remote" }],
    [6, { kind: "startup" }],
    [7, { floor: 60000 }],
    [8, { value: "copilot" }],
    [9, { value: 5 }],
  ];
  for (const [step, body] of answers)
    await call(person, "PUT", `/api/v1/profile/answers/${step}`, body, "PUT /profile/answers/{n}");
  await call(person, "POST", "/api/v1/profile/cv/text", { text: CV(person.n) }, "POST /profile/cv/text", [200, 201, 202]);
}

const pick = (items) => items[Math.floor(Math.random() * items.length)];

/** One thing a person does, checked against what they have done before. */
async function act(person) {
  const roll = Math.random();
  if (roll < 0.25) {
    const { json } = await call(person, "POST", "/api/v1/matches/refresh", {}, "POST /matches/refresh");
    if (json?.matches) person.matches = json.matches.map((match) => match.id);
  } else if (roll < 0.4) {
    const { json } = await call(person, "GET", "/api/v1/matches", undefined, "GET /matches");
    if (json?.matches) {
      person.matches = json.matches.map((match) => match.id);
      // A role they turned down never comes back.
      for (const id of json.matches.map((match) => match.id))
        if (person.dismissed.has(id)) note("isolation", `${person.email}: a role turned down came back`);
    }
  } else if (roll < 0.5 && person.matches.length > 1) {
    const id = pick(person.matches.filter((one) => !person.applied.has(one)));
    if (!id) return;
    const mark = Math.random() < 0.3 ? "dismissed" : "saved";
    const { status } = await call(person, "PUT", `/api/v1/matches/${id}/mark`, { mark }, "PUT /matches/{id}/mark", [200, 404]);
    // Keeping a role takes back turning it down: the two marks exclude each other.
    if (status === 200 && mark === "dismissed") {
      person.dismissed.add(id);
      person.matches = person.matches.filter((one) => one !== id);
    }
    if (status === 200 && mark === "saved") person.dismissed.delete(id);
  } else if (roll < 0.62 && person.matches.length > 0) {
    const id = pick(person.matches.filter((one) => !person.dismissed.has(one)));
    if (!id) return;
    const stage = pick(["sent", "replied", "interview", "offer"]);
    const { status, json } = await call(person, "PUT", `/api/v1/applications/${id}`, { stage }, "PUT /applications/{id}", [200, 404]);
    if (status === 200) {
      person.applied.set(id, stage);
      const mine = json.applications.find((one) => one.id === id);
      if (mine?.stage !== stage) note("isolation", `${person.email}: the stage just set reads back as ${mine?.stage}`);
    }
  } else if (roll < 0.72) {
    const { json } = await call(person, "GET", "/api/v1/applications", undefined, "GET /applications");
    for (const one of json?.applications ?? []) {
      // Only their own: every application listed is one they made, at the stage they last set.
      if (!person.applied.has(one.id)) note("isolation", `${person.email}: sees an application they never made`);
      else if (person.applied.get(one.id) !== one.stage)
        note("isolation", `${person.email}: an application reads ${one.stage}, set ${person.applied.get(one.id)}`);
    }
  } else if (roll < 0.84) {
    const format = pick(["classic", "modern", "minimal", "executive", "editorial", "technical", "sidebar", "plain"]);
    const contact = { name: `Person ${person.n} ${RUN}`, email: person.email, phone: "", location: "Toronto, ON", link: "" };
    const { status, json } = await call(person, "PUT", "/api/v1/cv", { format, contact }, "PUT /cv", [200, 409]);
    if (status === 200) {
      person.cvName = contact.name;
      if (json.cv.contact.name !== contact.name || json.cv.format !== format)
        note("isolation", `${person.email}: their CV reads back as ${json.cv.contact.name}, ${json.cv.format}`);
    }
  } else if (roll < 0.94) {
    const { status, json } = await call(person, "GET", "/api/v1/cv", undefined, "GET /cv", [200, 409]);
    if (status === 200) {
      if (person.cvName && json.cv.contact.name !== person.cvName)
        note("isolation", `${person.email}: GET /cv shows ${json.cv.contact.name}`);
      if (!json.cv.content.experience?.length && !json.cv.content.skills?.length)
        note("unexpected", `${person.email}: a read CV with nothing in it`);
    }
  } else {
    await employer(person);
  }
}

/** A person who acts for a company: their own, made once, and a role written for it. */
async function employer(person) {
  if (!person.company) {
    const { status, json } = await call(
      person,
      "POST",
      "/api/v1/employer/companies",
      { name: `Load ${RUN} ${person.n}` },
      "POST /employer/companies",
      [201, 409],
    );
    if (status === 201) person.company = json.companies[0].id;
    return;
  }
  const { status, json } = await call(
    person,
    "POST",
    `/api/v1/employer/companies/${person.company}/postings`,
    { title: `Analyst ${person.n}` },
    "POST /employer/.../postings",
    [201, 409],
  );
  if (status === 201) person.postings.push(json.posting.id);
  const { json: mine } = await call(person, "GET", "/api/v1/employer", undefined, "GET /employer");
  for (const company of mine?.companies ?? [])
    if (company.id !== person.company) note("isolation", `${person.email}: sees a company they do not act for`);
}

/** A request that should have been refused was answered: someone reached what is not theirs. */
const breached = (status, what) => {
  if (typeof status === "number" && status >= 200 && status < 300) note("isolation", what);
};

/** Someone else's things, asked for directly: every one must answer as if it were not there. */
async function trespass(people) {
  const owners = people.filter((one) => one.postings.length || one.applied.size);
  for (const owner of owners.slice(0, 20)) {
    const stranger = people[(owner.n + 1) % people.length];
    for (const id of owner.postings.slice(0, 2)) {
      const read = await call(stranger, "GET", `/api/v1/employer/postings/${id}`, undefined, "GET someone else's posting", [404]);
      breached(read.status, `${stranger.email} opened ${owner.email}'s draft`);
      const changed = await call(stranger, "PUT", `/api/v1/employer/postings/${id}`, { title: "Taken" }, "PUT someone else's posting", [404]);
      breached(changed.status, `${stranger.email} changed ${owner.email}'s draft`);
    }
    if (owner.company) {
      const wrote = await call(stranger, "POST", `/api/v1/employer/companies/${owner.company}/postings`, { title: "x" }, "POST to someone else's company", [404]);
      breached(wrote.status, `${stranger.email} wrote a posting for ${owner.email}'s company`);
    }
  }
  // No session, or a made-up one: nobody's data.
  for (const path of ["/api/v1/matches", "/api/v1/applications", "/api/v1/cv", "/api/v1/employer"]) {
    breached((await call(null, "GET", path, undefined, "GET without a session", [401])).status, `${path} answered without a session`);
    breached((await call({ cookie: "__Host-session=forged" }, "GET", path, undefined, "GET with a forged session", [401])).status, `${path} answered a forged session`);
  }
}

function percentile(sorted, p) {
  if (sorted.length === 0) return 0;
  return sorted[Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length))];
}

function report(started) {
  const elapsed = (performance.now() - started) / 1000;
  let total = 0;
  const rows = [...stats.entries()].sort((a, b) => b[1].times.length - a[1].times.length);
  console.log("endpoint".padEnd(32), "count".padStart(6), "p50".padStart(7), "p95".padStart(7), "p99".padStart(7), "max".padStart(7), " statuses");
  for (const [name, entry] of rows) {
    const sorted = [...entry.times].sort((a, b) => a - b);
    total += sorted.length;
    const statuses = [...entry.statuses.entries()].map(([status, count]) => `${status}:${count}`).join(" ");
    console.log(
      name.slice(0, 32).padEnd(32),
      String(sorted.length).padStart(6),
      ...[50, 95, 99].map((p) => percentile(sorted, p).toFixed(0).padStart(7)),
      sorted.at(-1).toFixed(0).padStart(7),
      "",
      statuses,
    );
  }
  const by = (kind) => problems.filter((one) => one.kind === kind);
  console.log(`\n${total} requests in ${elapsed.toFixed(1)} s: ${(total / elapsed).toFixed(0)} a second`);
  // The use phase alone, every endpoint together: one line to compare runs by.
  const all = [...stats.entries()]
    .filter(([name]) => !/sign-up|answers|cv\/text|someone else|session/.test(name))
    .flatMap(([, entry]) => entry.times)
    .sort((a, b) => a - b);
  const statuses = new Map();
  for (const [, entry] of stats)
    for (const [status, count] of entry.statuses) statuses.set(status, (statuses.get(status) ?? 0) + count);
  console.log(
    "SUMMARY " +
      JSON.stringify({
        users: USERS,
        concurrency: CONCURRENCY,
        requests: total,
        per_second: Math.round(all.length / SECONDS),
        p50: Math.round(percentile(all, 50)),
        p95: Math.round(percentile(all, 95)),
        p99: Math.round(percentile(all, 99)),
        max: Math.round(all.at(-1) ?? 0),
        busy: statuses.get(503) ?? 0,
        server_errors: [...statuses.entries()].filter(([s]) => typeof s === "number" && s >= 500 && s !== 503).reduce((n, [, c]) => n + c, 0),
        timeouts: (statuses.get("timeout") ?? 0) + (statuses.get("network") ?? 0),
        isolation: tally.isolation,
      }),
  );
  for (const kind of ["failure", "isolation", "unexpected"]) {
    const found = by(kind);
    const counts = new Map();
    for (const one of found) counts.set(one.what, (counts.get(one.what) ?? 0) + 1);
    console.log(`${kind}: ${tally[kind]}${tally[kind] > found.length ? ` (the first ${found.length} listed)` : ""}`);
    for (const [what, count] of [...counts.entries()].slice(0, 12)) console.log(`  ${count} x ${what}`);
  }
  return tally.failure + tally.isolation;
}

const started = performance.now();
const people = Array.from({ length: USERS }, (_, n) => ({
  n,
  email: `load-${RUN}-${n}@example.ca`,
  cookie: undefined,
  matches: [],
  dismissed: new Set(),
  applied: new Map(),
  postings: [],
}));

console.log(`${USERS} people, ${CONCURRENCY} at a time, ${SECONDS} s of use, against ${BASE}`);
const phase = performance.now();
await pool(people, SIGNUPS, (person) =>
  call(person, "POST", "/api/v1/auth/sign-up", { email: person.email, password: "a long enough password", age_confirmed: true }, "POST /auth/sign-up", [201]),
);
console.log(`signed up in ${((performance.now() - phase) / 1000).toFixed(1)} s`);
const ready = people.filter((person) => person.cookie);
await pool(ready, CONCURRENCY, onboard);
console.log(`onboarded in ${((performance.now() - phase) / 1000).toFixed(1)} s`);

const until = performance.now() + SECONDS * 1000;
// Each of the concurrent loops has its own people, so what a person did is known before
// their next request. (One person in many tabs at once is tested by the server's own tests.)
await Promise.all(
  Array.from({ length: Math.min(CONCURRENCY, ready.length) }, async (_, worker) => {
    const mine = ready.filter((_, index) => index % CONCURRENCY === worker);
    for (let i = 0; performance.now() < until; i++) await act(mine[i % mine.length]);
  }),
);
await trespass(ready);
const bad = report(started);
process.exit(bad > 0 ? 1 : 0);

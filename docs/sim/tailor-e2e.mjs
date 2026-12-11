// End to end for step 35 (docs/tasks/M2-35.md test 4), against a running server whose model is
// docs/sim/stand-in-model.mjs and whose flag `tailoring` is on. `setup`: a new person signs up,
// answers, pastes a CV and gets matches (kept in tailor-session.json in the folder it runs in;
// prints PERSON <email>). `prepare <n>`: asks for a tailored CV for match n, waits up to 30 s
// and prints RESULT with what it became and JOB <id>. Restart the stand-in model in another
// mode (good, hostile, error) between prepares to see each outcome.
// Usage: node tailor-e2e.mjs <base> setup | node tailor-e2e.mjs <base> prepare <n> [expected]
// With an expected status (ready, failed, queued), it exits 1 when the result is another.
import { readFileSync, writeFileSync } from "node:fs";
const BASE = process.argv[2] ?? "http://127.0.0.1:8080";
const PHASE = process.argv[3] ?? "setup";
let cookie = PHASE === "prepare" ? JSON.parse(readFileSync("tailor-session.json")).cookie : "";
async function call(method, path, body) {
  const response = await fetch(BASE + path, {
    method,
    headers: { Accept: "application/json", ...(body ? { "Content-Type": "application/json" } : {}), ...(method === "GET" ? {} : { Origin: BASE }), ...(cookie ? { Cookie: cookie } : {}) },
    body: body ? JSON.stringify(body) : undefined,
  });
  const set = response.headers.get("set-cookie");
  if (set) cookie = set.split(";")[0];
  const text = await response.text();
  return { status: response.status, json: text ? JSON.parse(text) : undefined };
}
if (PHASE === "prepare") {
  const { matches } = JSON.parse(readFileSync("tailor-session.json"));
  const match = matches[Number(process.argv[4] ?? 0)];
  const asked = await call("POST", `/api/v1/matches/${match}/prepare`, {});
  console.log("prepare", asked.status, asked.json?.prepared?.status ?? JSON.stringify(asked.json));
  let last;
  for (let i = 0; i < 60; i++) {
    last = (await call("GET", `/api/v1/matches/${match}/prepared`)).json?.prepared;
    if (last && last.status !== "queued" && last.status !== "writing") break;
    await new Promise((r) => setTimeout(r, 500));
  }
  console.log("RESULT", JSON.stringify({ id: last?.id, status: last?.status, problem: last?.problem }));
  console.log("JOB", match);
  const expected = process.argv[5];
  if (expected && last?.status !== expected) {
    console.log(`FAIL expected ${expected}, got ${last?.status}`);
    process.exit(1);
  }
  process.exit(0);
}
const email = `tailor-${Date.now()}@example.com`;
console.log("sign-up", (await call("POST", "/api/v1/auth/sign-up", { email, password: "a long enough password", age_confirmed: true })).status);
console.log("PERSON", email);
const answers = [[1, { value: "now" }], [2, { value: "citizen_pr" }], [3, { roles: ["data-analyst", "data-scientist"] }], [4, { value: "mid" }], [5, { mode: "remote" }], [6, { kind: "startup" }], [7, { floor: 60000 }], [8, { value: "copilot" }], [9, { value: 5 }]];
for (const [step, body] of answers) await call("PUT", `/api/v1/profile/answers/${step}`, body);
const cv = "Ada Example\nData Analyst, Shopify, 2022 to present\nBuilt weekly revenue dashboards in SQL and Python\nEducation: BMath, University of Waterloo, 2020\nSkills: SQL, Python";
console.log("cv pasted", (await call("POST", "/api/v1/profile/cv/text", { text: cv })).status);
for (let i = 0; i < 40; i++) {
  const { json } = await call("GET", "/api/v1/profile/cv");
  if (json?.document?.status === "done") break;
  await new Promise((r) => setTimeout(r, 250));
}
const { json: found } = await call("POST", "/api/v1/matches/refresh", {});
const matches = found?.matches ?? [];
console.log("matches", matches.length);
writeFileSync("tailor-session.json", JSON.stringify({ cookie, matches: matches.map((m) => m.id) }));

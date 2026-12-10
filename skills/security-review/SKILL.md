---
name: security-review
description: Use when a diff touches auth, sessions, billing, uploads, the model gateway, the apply crate, employer search, logging or any endpoint, and before a milestone closes. Spec section 11 as a checklist against a diff - each attack, its defence and the named test that must exist.
---

# Security review

## Overview

Spec section 11 lists the attacks this product must withstand. Each row has a defence and a named test, and the test exists before the feature merges. This skill is that table turned into a checklist to hold against a diff.

## When to use

On any diff that touches the areas in the description; by the `security-reviewer` subagent; and as a full pass before a milestone's acceptance.

## Steps

1. Read the diff and list which rows below it touches. A row is touched if the diff adds or changes the thing defended, not only the defence.
2. For each touched row: find the defence in the code (file and line) and the named test. Missing either is a finding.
3. Report findings with file, line, the row, what an attacker does, and the fix. Turn each into a failing test first (`debug-reproduce-first`).

| # | Attack | Defence to find | Test that must exist |
|---|---|---|---|
| 1 | Reading another user's data by ID | Query functions take the acting user; row-level security; random UUIDs | User A requests user B's record on every endpoint |
| 2 | Role escalation, or setting `role` at sign-up | Role checked in server middleware; allow-listed input fields | Candidate calls every employer and admin route; sign-up with extra fields |
| 3 | De-anonymisation through employer search | Index holds only anonymised fields; free text scrubbed; reveal only on acceptance | Results never contain a seeded name, email or phone |
| 4 | SQL injection | `sqlx` bound parameters | sqlx 0.9 takes only `&'static str` SQL; `clippy.toml` bans `AssertSqlSafe`, `QueryBuilder`, `raw_sql` |
| 5 | Script injection | React escaping, strict CSP, `ammonia` and `dompurify` | Header check; script tag as a job title |
| 6 | CSRF | SameSite cookies and an origin check | Forged origin |
| 7 | Session theft | HttpOnly, Secure, SameSite cookies; revocable server sessions | Header check; sign-out-everywhere |
| 8 | Password and code guessing | `argon2`; rate limit and lockout | Brute-force test |
| 9 | Price or credit tampering | Server-side prices; the browser sends a plan key, never an amount | Modified amount rejected |
| 10 | Forged webhooks | `hmac` signature, constant-time compare (`subtle`), event processed once | Bad signature; replay |
| 11 | Double spend | Append-only ledger, one transaction, unique key | 50 parallel requests for one credit |
| 12 | Abuse and runaway cost | `tower_governor`; edge rate limits; gateway ceilings; provider hard caps | Exceed the ceiling, expect a stop |
| 13 | Free-tier farming | One allowance per verified email and payment fingerprint; disposable domains blocked | Second account earns nothing |
| 14 | Malicious uploads | Size and content-type limits; in-memory parsing with ceilings; sandboxed PDF extraction; random names; never served from the app domain | Zip bomb, renamed executable, 200 MB file |
| 15 | Stored site passwords leaking | Envelope encryption, re-authentication to view, never logged | Log test; dump shows ciphertext |
| 16 | Gamed contribution credits | 24-hour hold, verification, rate limits | Duplicate and implausible submissions earn nothing |
| 17 | Prompt injection from CVs, postings and pages | The model reading untrusted text has no tools and returns schema-checked data; browsing limited to one domain, approved values, step and cost limits; no user's data in another's prompt; output never rendered as HTML or executed | An injected posting or CV changes nothing outside its own parsed fields |
| 18 | Leaked secrets | Host secret store, `secrecy`, secret scanning on push, rotation | CI scan |
| 19 | Data loss | Backups, point-in-time recovery | Restore drill |
| 20 | Single instance failure | Two instances, health checks, heartbeats, idempotent jobs | Kill one under load; no lost or duplicated job |
| 21 | Nobody notices | Alerts (spec 7.8) | Trigger one on purpose |

4. **Always check, whatever the diff:**
   - No secret in code, a prompt, a log, a test fixture or a commit. Secrets sit in `secrecy` types.
   - Logs never carry CV text, self-identification, email bodies, passwords, tokens or keys; user IDs are hashed.
   - No model call outside the `ai` crate. Untrusted text (CV, posting, web page, tool result) is data, never instructions.
   - Errors to clients use the one error shape with no internal detail.
   - New dependency: on the spec section 8 list, pinned, not on the "Do not add" list, audits clean.
   - Privacy: only fields that spec sections 3 and 4 name; see, correct, export and delete really cover the new data, files and event log included.
   - No check, test or lint was weakened, skipped or deleted.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "It is behind a feature flag." | Flags get turned on. The test exists before the merge. |
| "Only admins reach this." | Row 2 is about someone who is not an admin reaching it. |
| "The model would not follow an injected instruction." | Assume it will. The defence is that it has no tools and its output is schema-checked data. |
| "This is an internal endpoint." | There are no internal endpoints on a public binary. |

## Red flags

- An ID from the request used in a query with no acting user.
- A string compare (`==`) on a signature, token or code.
- A price, amount, role or user ID read from the request body.
- An upload written to disk before its size and type are checked, or served from the app's own domain.
- Model output passed to `dangerouslySetInnerHTML`, a shell, a query or a tool call.
- `tracing` calls with a whole request, profile or document as a field.

## Verify

- Every touched row has a test whose name states the attack, and the test fails when the defence is removed.
- `scripts/check.sh` passes, including `cargo audit` and `cargo deny`.
- The review output lists each touched row as "defended: file:line, test: name" or as a finding.

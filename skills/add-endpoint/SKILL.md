---
name: add-endpoint
description: Use when adding or changing an HTTP route under /api/v1. The order of work - exported type, garde validation at the edge, authorisation, a query function that takes the acting user, the one error shape, idempotency, and the tests each endpoint must have.
paths: crates/http/**
---

# Add an endpoint

## Overview

An endpoint is a thin layer in the `http` crate: it validates input, establishes who is asking, calls one public function of the crate that owns the data, and returns a typed response or the one error shape. Business rules live in the owning crate, never in the handler.

## When to use

Any new route, or a change to a route's input, output, authorisation or status codes.

## Steps

1. **Types first.** Define request and response types in Rust with `serde`, derive `ts_rs::TS` so the front end gets them, and `utoipa` schema. No hand-written TypeScript copy.
2. **Validate at the edge** with `garde` on the request type: lengths, ranges, formats, enumerations. The request type contains only the fields a client may set (allow-list). Fields such as `role`, `user_id`, `price` or `status` are never read from the client; reject unknown fields (`deny_unknown_fields`).
3. **Authorise in middleware.** The session gives the acting user and role. Role checks are in server middleware on the route group, not in the handler body and never in the browser.
4. **Call the owning crate** through a public function whose first argument is the acting user. The function uses `sqlx` bound parameters and runs with the user set for row-level security (`db-and-migrations`). Asking for another user's record returns "not found", not "forbidden", so IDs cannot be probed.
5. **Errors.** Map every failure to `{ "error": { "code", "message", "request_id" } }` with the right status. No stack trace, SQL text or internal detail to the client. Log the cause with the request ID (`errors-and-logging` rules: never CV text, self-identification, email bodies, passwords, tokens or keys).
6. **State-changing requests** accept an `Idempotency-Key`; a repeat with the same key returns the first result and does nothing twice. The origin check (CSRF) is already done for every route by `crates/http/src/origin.rs`; do not add one per route, and keep the route inside `with_middleware`.
7. **Lists** use cursor pagination with a server-side maximum page size.
8. **Rate limit** the route group with `tower_governor`; tighter on sign-in and anything that costs model money.
9. **Tests** (in this order, before the handler is finished):
   - success, with an `insta` snapshot of the response;
   - each validation failure returns the error shape;
   - no session returns 401; wrong role returns 403;
   - user A requesting user B's record gets "not found" (spec section 11, first row);
   - extra fields in the body are rejected;
   - a repeated `Idempotency-Key` has one effect;
   - a forged origin is refused.
10. Performance: p95 under 300 ms excluding model calls. Anything slower goes to a background job and reports progress by server-sent events.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "The front end never sends that field." | An attacker does. Allow-list on the server. |
| "This route is read-only, it needs no user check." | Reading another user's data is the first attack in section 11. |
| "I will put the rule in the handler for now." | Then the worker and the admin console bypass it. Rules live in the owning crate. |
| "403 is more honest than 404." | It confirms the record exists. Return "not found". |

## Red flags

- `format!` anywhere near a query.
- A handler that takes an ID from the path and no acting user.
- A response type built from a database row with `SELECT *`.
- An error message that contains a table name, a path or a library error.
- A new route with fewer tests than step 9 lists.

## Verify

- `scripts/check.sh` passes, including the boundary check (`http` may call every crate; nothing calls `http`).
- The exported TypeScript type exists and the front end compiles against it.
- The seven tests of step 9 exist by name for the route.

---
name: test-strategy
description: Use when deciding which tests a change needs, writing them, or judging whether a diff is tested. The test kinds of spec 7.11 (unit, property, snapshot, integration, end-to-end with accessibility checks), the named security tests of section 11, and the 80% changed-line coverage rule.
---

# Test strategy

## Overview

Tests are written first and are the definition of the task. Each kind of test has a job; use the cheapest kind that can fail for the reason you care about. Changed lines need at least 80% coverage, and `scripts/check.sh` enforces it.

## When to use

At step 1 of the task loop (choosing acceptance tests), at step 3 (writing them first), and in review (is this behaviour tested?).

## Steps

1. **Choose the kind.**

   | Kind | Where | Use for |
   |---|---|---|
   | Unit | Beside the code (`#[cfg(test)]`) | One function's rules and edge cases |
   | Property (`proptest`) | Beside the code | The ledger, de-duplication, parsers: anything with an invariant ("the balance is never negative", "parse then print is stable") |
   | Snapshot (`insta`) | Beside the code | API responses and prompts, so a change is seen in review |
   | Integration | `crates/<name>/tests/` | Queries, row-level security, the queue, against a real PostgreSQL in Docker |
   | End-to-end (Playwright) | `web/e2e/` | A user's path, with `axe` checks, at 390, 834 and 1440 wide, light and dark |
   | Script | `scripts/tests/` | Repository tooling: checks, hooks, CI, agent set-up |
   | Evaluation set | `evals/<task>/` | Model tasks; run on every prompt, route or model change |

2. **Write the failing test first** and read the failure. It must fail because the behaviour is missing, not because of a typo.
3. **Cover the unhappy paths:** empty, too long, wrong type, repeated, concurrent, another user's ID, expired session.
4. **Security rows.** Every row of spec section 11 has a named test before its feature merges. Name the test after the attack (`user_a_cannot_read_user_b_application`, `forged_webhook_signature_is_rejected`, `fifty_parallel_requests_spend_one_credit`).
5. **A check must be able to fail.** For every new check or guard, include a case that shows it rejecting the bad input, and make it fail closed: "nothing matched" is not "ok" unless the test proves there was nothing to match.
6. **Keep tests honest:** no sleeping for time (inject the clock), no network (record a sample), no order dependence, no real email, card or application.
7. **Coverage.** `scripts/check.sh` measures changed executable lines against `origin/main` and fails under 80%. Raise it with tests of behaviour, not by excluding lines.
8. **A logging test** fails if a known secret pattern appears in log output (spec 7.8).

## Excuses, answered

| Excuse | Answer |
|---|---|
| "It is glue code, nothing to test." | Glue is where the wrong user ID gets passed. Test the wiring once. |
| "A mock database is faster." | It does not run row-level security or constraints. Integration tests use a real PostgreSQL. |
| "The snapshot changed, I will just accept it." | Read the difference first. An accepted snapshot is a reviewed change. |
| "Coverage is at 79%, I will lower the threshold." | Never weaken a check. Write the test. |
| "The test is flaky, I will mark it ignored." | A skipped test is a weakened check. Find the cause (`debug-reproduce-first`). |

## Red flags

- `#[ignore]`, `.skip`, `.only`, a commented-out assertion, or a test with no assertion.
- A test that passes when the code under test is deleted.
- A guard with tests only for what it allows.
- A security row in section 11 touched by the diff with no test named for it.

## Verify

- `scripts/check.sh` passes, including "coverage on changed lines".
- For each acceptance test in the contract: the test exists, and breaking the behaviour by hand makes it fail.

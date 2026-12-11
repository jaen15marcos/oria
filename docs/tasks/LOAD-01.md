# LOAD-01 Many people at once

Written after the fact (2026-12-11) so the quality gate can judge it; the work is in the twelve commits from "Many requests at once: four races found by new tests and fixed at the root" to "Docs: the model slow or failing under load". Method, measurements and what is not done: `docs/LOAD.md`; decisions LOG #105 to #114, D-39, D-40.

## Goal

The owner's instruction of 2026-12-11: make the product correct and stable with many people using it at once. Find races, shared-state faults, contention and limits; fix each at its cause with a test; measure.

## Acceptance tests

1. `cargo test -p http@0.1.0 -- concurrency_tests`: eight race tests (one account per address, one application per role, one company per name, the limits held, one consistent state from many tabs, each person sees only their own, one reminder and one summary from senders at once, one model call from many tabs).
2. `cargo test -p http@0.1.0 -- accounts`: password hashing a few at a time and a long wait answered 503 busy; no database connection in time is 503 busy with Retry-After; the session check is one call and leaves the scope as it found it; a query cut off by a database restart is 503 busy and a bad query still 500.
3. `cargo test -p http@0.1.0 -- worker`: one worker leads and another takes over when it stops; a tick runs many people several at once and each once; a pass asked to stop starts nothing new and the next one does the work.
4. `cargo test -p http@0.1.0 -- every_foreign_key_has_an_index_that_starts_with_its_columns many_calls_at_once_add_up_exactly config_sizes_the_database_pool`: migrations 0026 to 0028.
5. `cd web && npx vitest run src/api.test.ts`: a busy read or PUT is asked again once; a second busy is shown; a POST is sent once.
6. Load run (not in `scripts/check.sh`; needs a release server and the stand-in model): `node docs/sim/load.mjs --users 400 --seconds 30 --concurrency 50` exits 0 with no 5xx, timeout or answer holding someone else's data.

Review of 2026-12-11 (quality gate, FAIL): the summary test allowed none; the tick test did not prove several runs at once; the load run could exit 0 after a stranger's request succeeded or past 400 problems. Fixed: exactly one summary; a model stub counts the runs in flight (between 2 and 8; with one at a time the test fails); the run counts every problem and any success of a stranger or of no or a forged session as a breach.

## Not done here

Skipping the refresh when nothing changed (D-40). One model call per person across several web servers. A limit per network address (step 43, D-18). A real host and a real model.

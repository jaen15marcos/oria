# Budget

Limit: US$100, usable until Friday 11 December 2026. Thresholds: US$70 switch the main session to Opus 5.5; US$90 start no new task; US$95 stop and write `docs/HANDOFF.md`.

Main session model: Fable 5.2 (`claude-fable-5-2`) until 2026-12-09 (M0-10), Opus 5.5 (`claude-opus-5-5`) after it. Subagents: Opus 5.5.

Costs marked "est." are the agent's rough estimate, because `/cost` cannot be read from inside a headless session (`docs/decisions/OPEN.md` #2). The owner's figure at the start of each session overrides the running total.

| Date | Task | Cost (US$) | Running total (US$) | Note |
|---|---|---|---|---|
| 2026-12-09 | session start | | 0.00 | Owner's figure |
| 2026-12-09 | M0-01 | 3.00 est. | 3.00 est. | About 2.00 build, 1.00 quality gate (one Opus 5.5 run, 34k tokens) |
| 2026-12-09 | session start | | 1.31 | Owner's figure; replaces the estimate above (M0-01 really cost 1.31) |
| 2026-12-09 | M0-02 | 6.00 est. | 7.31 est. | About 3.50 build, 2.50 quality gate (one Opus 5.5 reviewer, five reviews: four FAIL, then PASS; 89k tokens of context by the end). The gate share is high because the coverage script took four fixes |
| 2026-12-09 | session start | | 7.29 | Owner's figure; replaces the estimate above (M0-02 really cost 5.98) |
| 2026-12-09 | M0-03 | 5.50 est. | 12.79 est. | About 4.00 build (13 skills, 3 subagents, 5 hooks, installer, 2 tests), 1.50 quality gate (one Opus 5.5 reviewer, three reviews: two FAIL, then PASS; 72k tokens of context by the end) |
| 2026-12-09 | session start | | 13.72 | Owner's figure; replaces the estimate above (M0-03 really cost 6.43) |
| 2026-12-09 | M0-04 | 7.50 est. | 21.22 est. | About 5.50 build (token file, 13 components, gallery, 184 tests, check and CI wiring), 2.00 quality gate (one Opus 5.5 reviewer, two reviews: FAIL, then PASS; about 100k tokens of context by the end). No design review: no browser in the sandbox |
| 2026-12-09 | session start | | 21.69 | Owner's figure; replaces the estimate above (M0-04 really cost 7.97) |
| 2026-12-09 | M0-05 | 6.50 est. | 28.19 est. | About 5.00 build (the `http` crate: health, request IDs, error shape, logs, configuration, static files, flag rules; pin check; 3 script and process tests), 1.50 quality gate (one Opus 5.5 reviewer, two reviews: FAIL, then PASS; about 75k tokens of context by the end) |
| 2026-12-09 | session start | | 27.11 | Owner's figure; replaces the estimate above (M0-05 really cost 5.42) |
| 2026-12-09 | M0-06 | 6.00 est. | 33.11 est. | About 4.50 build (stop on SIGTERM with in-memory and child-process tests, Dockerfile, image lint with 56 fault cases, CI smoke script), 1.50 quality gate (one Opus 5.5 reviewer, two reviews: FAIL, then PASS; about 100k tokens). Main session still on Fable 5.2 |
| 2026-12-09 | session start | | 31.72 | Owner's figure; replaces the estimate above (M0-06 really cost 4.61) |
| 2026-12-09 | M0-07 (blocked, not built) | 3.00 est. | 34.72 est. | No PostgreSQL the agent can reach, so no code. About 2.00 main session (reading, the M0-07 contract and plan, the broken change for the gate), 1.00 quality gate (one Opus 5.5 reviewer, one review of the deliberately broken change: FAIL, as M0 acceptance requires; 30k tokens). Main session still on Fable 5.2 |
| 2026-12-09 | session start | | 33.59 | Owner's figure; replaces the estimate above (the M0-07 session and the first M0-08 session, which ended in the middle of its review, really cost 1.87 together) |
| 2026-12-09 | M0-08 | 4.50 est. | 38.09 est. | This session only: about 3.00 main session (the fixes after the first review, a tighter attribute rule and no macro definitions, the fixes after the second review), 1.50 quality gate (one Opus 5.5 reviewer, two reviews in this session: FAIL, then PASS; about 100k tokens). The task took three reviews in all. Main session still on Fable 5.2 |
| 2026-12-09 | session start | | 37.39 | Owner's figure; replaces the estimate above (the M0-08 session really cost 3.80) |
| 2026-12-09 | M0-07 (built, not merged) | 12.50 est. | 49.89 est. | About 10.00 main session (compose PostgreSQL, `sqlx` read from source, pool, migration, flag loader, `/readyz`, `migrate` mode, 4 new scripts and 3 script tests, CI and smoke script, five full check runs outside the sandbox, the image smoke run), 2.50 quality gate (one Opus 5.5 reviewer, two reviews: FAIL with six findings, then FAIL only because it cannot run the check itself; about 120k tokens). Main session still on Fable 5.2 |
| 2026-12-09 | session start | | 45.00 | Owner's figure. The M0-07 session was still running when this figure was taken and went on for about 25 minutes (two more commits, a status update); what it spent after that is in no ledger, so the true total is somewhat higher than the lines below (`docs/decisions/OPEN.md` #45) |
| 2026-12-09 | M0-07 (gate and merge) | 1.50 est. | 46.50 est. | One fresh Opus 5.5 quality gate without a sandbox (107k tokens): PASS; merged |
| 2026-12-09 | M0-09 | 13.00 est. | 59.50 est. | About 8.50 main session (a long one: the tokens from the owner's notes, 13 components touched, 68 new tests, four rounds of design fixes, two rounds of gate fixes, status), 2.50 design review (one Opus 5.5 `apple-design-reviewer`, four passes: FAIL, FAIL, FAIL, PASS; 219k tokens by the end), 2.00 quality gate (one Opus 5.5 reviewer, three reviews: FAIL, FAIL, PASS; 116k tokens). Main session still on Fable 5.2; the switch to Opus 5.5 comes at 70 |
| 2026-12-09 | session start | | 66.97 | Owner's figure; replaces the estimate above (the M0-09 session and what followed it really cost about 22) |
| 2026-12-09 | M0-10 | 6.00 est. | 72.97 est. | About 4.50 main session (the spec and the documents read, the headers module with five tests, the browser check of the policy, one front-end test, three decisions), 1.50 quality gate (one Opus 5.5 reviewer, two reviews: FAIL, then PASS; 53k tokens). No M1 task was started (`docs/decisions/OPEN.md` #48) |
| 2026-12-09 | model switch | | 72.97 est. | The total passed US$70 during M0-10, which was finished on Fable 5.2 (a headless session cannot run `/model`). **From the next session on the main session runs on Opus 5.5** (`claude-opus-5-5`): start the build loop with that model |
| 2026-12-09 | session start | | 70.12 | Owner's figure; replaces the estimate above (M0-10 and what followed it cost less than estimated) |
| 2026-12-09 | M0-11 | 4.00 est. | 74.12 est. | First session on Opus 5.5. About 3.00 main session (the spec and documents read, the origin module with seven tests, one decision), 1.00 quality gate (one Opus 5.5 reviewer, one review: PASS; 35k tokens) |
| 2026-12-10 | session start | | 74.09 | Owner's figure; replaces the estimate above |
| 2026-12-10 | M0-12 | 3.50 est. | 77.59 est. | Across two sessions on Opus 5.5. This session about 2.00 main session (the documents read, a flaky readiness test fixed, checks), 1.00 quality gate (one Opus 5.5 reviewer, second review: PASS; 40k tokens); the first session's build and first review about 0.50 beyond the 74.09 already counted |
| 2026-12-10 | session start | | 75.71 | Owner's figure; replaces the estimate above |
| 2026-12-10 | M0-13 | 2.80 est. | 78.51 est. | On Opus 5.5. About 2.00 main session (the documents and spec sections read, one test made to run for both overlays, the cover's overlay, a browser check), 0.80 quality gate (one Opus 5.5 reviewer, one review: PASS; 31k tokens) |

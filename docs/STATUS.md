# Status

Read this, `docs/lessons.md` and the top of `docs/budget.md` at the start of every session. Keep this file under 150 lines: it is read every time, so every line costs money. History lives in git and in `docs/decisions/LOG.md`; do not copy it here.

## Where the build is

- **M0 foundations: done** (M0-01 to M0-11, 2026-12-09). Contracts in `docs/tasks/M0-*.md` are history.
- **M0-12** (`Cache-Control` on every response, `crates/http/src/cache.rs`) and **M0-13** (the full-screen cover locks page scroll) merged 2026-12-10, before the review below.
- **Cleanup, 2026-12-10** (an outside review, applied by the owner): removed the duplicate `agent-setup/` and its installer, the Stop hook, the text SQL lint, the Dockerfile lint and the workspace-layout test; slimmed this file, the lessons and the decision log. See `docs/REVIEW-2026-12-10.md` for what changed and why.
- **M1 onboarding and matches: started.** The tasks are below; take the first unchecked one.

## M1 tasks

- [x] M1-01 Accounts and sessions (2026-12-10, outside review; `docs/tasks/M1-01.md`). Email and password only; Apple, Google, email link and passkeys come later on the same `sessions` table (LOG #52).
- [x] M1-01b Row-level security (2026-12-10, outside review; `docs/tasks/M1-01b.md`, LOG #56).
- [x] M1-02 Sign-in and sign-up screens (2026-12-10, outside review; `docs/tasks/M1-02.md`). **Design review not yet run:** run the `apple-design-reviewer` once on `/sign-in` and `/sign-up` at phone and desktop width, fix what it finds, then start M1-03.
- [x] M1-03 The ten questions (2026-12-10, outside review; `docs/tasks/M1-03.md`). Also closes two gaps of M1-01: the age confirmation at sign-up and account deletion (`DELETE /api/v1/me`), spec 3.1. Question 10 offers only "add it later" until M1-05.
- [x] M1-04 Role taxonomy and Canadian city list (2026-12-10, outside review; `docs/tasks/M1-04.md`). OWNER CONFIRM the occupation codes (LOG #60).
- [x] M1-05 CV intake and the evidence profile (2026-12-10, outside review; `docs/tasks/M1-05.md`). PDFs go to the model whole (LOG #63, OWNER CONFIRM).
- [x] M1-06 Job readers, de-duplication, open check, pay ranges (2026-12-10, outside review; `docs/tasks/M1-06.md`). Parsers tested against recorded board shapes; the board list in `crates/jobs/data/boards.json` is unverified (OWNER: curate it).
- [x] M1-07 The `ai` gateway (2026-12-10, outside review; `docs/tasks/M1-07.md`). The test sets come with the tasks that use them (M1-05, M1-08) and need the owner's labels.
- [ ] M1-08 Daily matching with reasons; daily email.
- [ ] M1-09 User simulation of the whole M1 flow.

## How the system works today

- **Server:** the binary `app` in `crates/http`. `cargo run --bin app -- web` serves the API under `/api`, `/healthz`, `/readyz` and the built front end from `APP_STATIC_DIR`. `cargo run --bin app -- migrate` applies migrations; `web` never migrates. Configured by `APP_BIND`, `APP_STATIC_DIR`, `APP_DATABASE_URL` (it does not read `.env`).
- **Every response** carries a UUIDv7 `x-request-id`, the security headers and content security policy (`headers.rs`), and one JSON log line. Errors use one shape (`http::error::ApiError`). State-changing requests pass the origin check (`origin.rs`).
- **Database:** PostgreSQL 18 from `compose.yaml` on `127.0.0.1:5432`. `scripts/dev-env.sh` writes the git-ignored `.env` once; then `docker compose up --detach --wait`. Migrations are pairs `crates/http/migrations/<n>_<name>.up.sql` and `.down.sql`, compiled in with `sqlx::migrate!()`. New tables use `DEFAULT uuidv7()` and the trigger function `set_updated_at()` from migration 0001.
- **Database tests:** `crate::db::tests::TestDb::migrated()` gives a pool on a schema of its own; end with `drop_schema()`. A router test without a database uses `test_support::no_database()`.
- **SQL:** sqlx 0.9 accepts only a `&'static str` as SQL, so a `format!` query does not compile. Bind every value. `clippy.toml` bans the escape hatches.
- **Accounts (M1-01):** `crates/http/src/accounts.rs`. `POST /api/v1/auth/sign-up`, `/sign-in`, `/sign-out`, `/sign-out-everywhere`, `GET /api/v1/me`. A handler that needs the user takes `accounts::CurrentUser` as an argument (401 otherwise). Cookie `__Host-session` (30 days), only the token's SHA-256 is stored. Rules for addresses, passwords and tokens are in `crates/auth`. Lockout: 5 failures per address in 15 minutes. The front end calls these with `credentials: "same-origin"`; the `__Host-` cookie needs HTTPS, so in local development run the dev server through the Vite proxy on `localhost` (browsers treat `localhost` as secure).
- **Profile (M1-03, M1-04):** `crates/profile` holds the rules: `taxonomy` (roles and cities from `crates/profile/data/*.json`, `classify_title` for postings), `questions` (what each answer accepts), `pay` (the three bands of question 7). `crates/http/src/profile.rs` stores them in `profiles` (one row per user, typed columns, `version` raised on every change) behind `GET /api/v1/profile`, `PUT /api/v1/profile/answers/{step}` (1 to 10; a step after the first unanswered one is 409) and `GET /api/v1/profile/pay-bands`. Reference lists: `GET /api/v1/reference/roles` and `/cities`. On screen: `web/src/screens/Onboarding.tsx`; a signed-in user sees it until `profile.complete`.
- **Job index (M1-06):** `crates/jobs` (the three readers into one `Posting`, Canada filter, `dedupe_key`, pay from structured fields or text, `Reader` with ETag/Last-Modified and a gap per host). `crates/http/src/jobs_index.rs`: `seed` the boards, `refresh` them (roles from `profile::taxonomy::classify_title`, cities from `cities_in`, level from `matching::seniority`), close what a board no longer lists, `pay_midpoints` for question 7. Tables `job_boards` and `jobs` (full-text `search` column) hold public data: no row-level security.
- **CV (M1-05):** `crates/profile/src/cv.rs` (file kind from the first bytes, Word text in memory with ceilings, the evidence schema and its check, the prompt, strength). `crates/http/src/cv.rs`: `PUT /api/v1/profile/cv` (the file is the body, 10 MB, `X-Filename`), `POST /api/v1/profile/cv/text`, `GET /api/v1/profile/cv`. Reading runs in a spawned task: `received`, `reading`, `understanding`, then `done`, `queued` (no model now; the worker retries) or `failed`. Evidence: `documents.evidence` and one `evidence_items` row per line. Test sets: `evals/` (drafts until the owner labels them).
- **Model gateway (M1-07):** `crates/ai`: `Gateway` with routes in order (Anthropic from `APP_ANTHROPIC_API_KEY`, then an OpenAI-compatible second route from `APP_MODEL_ROUTE2_URL`/`_KEY`/`_PREFIX`), three tries with growing delays on transient errors, a breaker per route, ceilings (`APP_AI_USER_DAILY_USD` 0.50, `APP_AI_PRODUCT_MONTHLY_USD` 50 by default), `complete_json` (check in code, one retry with the error, then the task's next model). Every call is a row in `model_calls` (`crates/http/src/ai_ledger.rs`), never the prompt. Handlers reach it as `state.ai`; with no key it answers `AiError::Unavailable`. Tests use `ai::testing::Scripted`.
- **Row-level security (M1-01b):** `users`, `sessions`, `feature_flag_users`, `sign_in_failures` force it. Work for a signed-in user runs in `db::as_user(&pool, id)`; sign-up, sign-in, sessions, flags and workers in `db::as_system(&pool)`. A query outside both sees no rows. Tests run as the plain role `oria_app_test`; write fixtures through `TestDb.admin`. A new table fails `every_table_but_the_listed_ones_forces_row_level_security` until it has a policy.
- **Flags:** `state.flags.current().is_enabled(key, user)`; flags are set with SQL until the owner console.
- **Front end:** React in `web/`. Every colour, size and space value lives in `web/src/tokens.css` (`tokens.test.ts` fails on a literal anywhere else and computes WCAG AA for every text pairing). Components are in `web/src/components/`, plain CSS. `web/src/App.tsx` decides the screen from the path (`web/src/router.tsx`: `usePath`, `navigate`, `Link`; no router library) and from `GET /api/v1/me`: signed out goes to `/sign-in`, signed in to `/`. `/gallery` is the component gallery, loaded lazily. Calls go through `web/src/api.ts` (`api()`, `account`, `ApiError` with the server's code and message). `npm run dev` proxies `/api` to the Rust server on 127.0.0.1:8080. Screens live in `web/src/screens/`. Bundle: 153 KB of a 200 KB budget.
- **Design:** `docs/OWNER_DESIGN_NOTES.md` wins over spec section 10 where they differ. Design review: `cd web && npm run dev`, then the `apple-design-reviewer` subagent with the address and the screen.
- **Rust dependencies** are pinned with `=` in the root `Cargo.toml` to the versions of spec section 8 (`scripts/pins.sh`). `cargo -p http` is ambiguous (the registry crate `http` exists): use `--workspace` or `--bin app`.
- **Container:** `Dockerfile` (distroless, non-root), base images pinned by digest and equal to the ones in `ci.yml`. `scripts/image-smoke.sh` builds and drives it (needs Docker and port 8080).

## Running the checks

`scripts/check.sh` runs everything (about 3 minutes once built). It needs the database above, `cargo-llvm-cov`, `cargo-audit`, `cargo-deny`, `jq`, Node 22. If the coverage tools live in the git-ignored `.tools/`, `.tools/env.sh` puts them on the path.

## Open for the owner

See `docs/OWNER_ACTIONS.md`. Nothing there blocks M1.

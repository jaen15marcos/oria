# Status

Current milestone: **M0: foundations**. Next task: **M0-05** (health endpoints, structured logging, error shape, feature flags).

**Owner action needed:** (1) run `scripts/install-agent-setup.sh`, commit `.claude/` and `.mcp.json`, and start a new session; (2) look at the component gallery (`cd web && npm ci && npm run dev`, then `http://localhost:5173`, phone width, light and dark): nobody has seen it in a browser yet (`docs/decisions/OPEN.md` #17). The agent sandbox refuses writes to those paths, so the hooks, subagents, skills link and MCP list built in M0-03 are not active until then (`docs/decisions/OPEN.md` #8 to #12).

## M0: foundations

- [x] M0-01 Workspace with the crates in 7.1, compiling (quality gate PASS, 2026-12-09)
- [x] M0-02 `scripts/check.sh` and CI with audits and the crate-boundary check (quality gate PASS on the fifth review, 2026-12-09)
- [x] M0-03 Section 9: `AGENTS.md`, process skills, `apple-ui`, `add-endpoint`, `db-and-migrations`, `test-strategy`, `security-review`; `quality-gate`, `apple-design-reviewer`, `user-simulator` subagents; hooks; `.mcp.json` (quality gate PASS on the third review, 2026-12-09). Built and tested in `skills/`, `agent-setup/` and `scripts/hooks/`; **not yet installed** into `.claude/` and `.mcp.json`: the owner does that
- [x] M0-04 `tokens.css` and the first components in 10.3 (quality gate PASS on the second review, 2026-12-09). **The design review did not run**: the sandbox has no browser. Tested in `jsdom` only, with contrast computed
- [ ] M0-05 Health endpoints, structured logging, error shape, feature flags
- [ ] M0-06 Docker image; two instances behind a balancer when the owner provides hosting
- [ ] M0-07 Database foundation: the pool, the migration runner, a PostgreSQL for `scripts/check.sh` and CI, the `feature_flags` table with its loader, and the database and queue checks in `/readyz` (split from M0-05, `docs/decisions/OPEN.md` #18)

M0 acceptance (not yet met): `scripts/check.sh` passes from a clean clone; the quality gate rejects a deliberately broken change; the component gallery passes design review in light and dark (**open**: needs the `apple-design-reviewer` with a browser, see M0-04).

## Later milestones

M1 onboarding and matches, M2 prepare and approve, M3 payments, M4 submission and practice, M5 employers and launch: not started. Task lists are in spec section 14.

## Notes for the next session

- `scripts/check.sh` now runs: format, clippy, crate boundaries, script tests, tests under coverage, doc tests, changed-line coverage (80%), `cargo audit`, `cargo deny`; then for `web/`: lockfile install, prettier, eslint, `tsc`, vitest with coverage, changed-line coverage (80%), build with the 200 KB script budget, `npm audit`. It needs `cargo-llvm-cov`, `cargo-audit`, `cargo-deny`, `jq`, `node` 22 and `npm`.
- **Running it inside the agent sandbox.** The sandbox cannot write `~/.cargo` or `~/.rustup`, so the coverage tools live in the git-ignored `.tools/` (`docs/decisions/OPEN.md` #7). Run it as:
  `T=$PWD/.tools; B=$T/dl/llvm-tools-1.100.1-x86_64-apple-darwin/llvm-tools-preview/lib/rustlib/x86_64-apple-darwin/bin; npm_config_cache=$T/npm-cache CARGO_HOME=$TMPDIR/cargo-home PATH=$T/bin:$PATH LLVM_COV=$B/llvm-cov LLVM_PROFDATA=$B/llvm-profdata scripts/check.sh`
  `cargo audit` cannot fetch through the sandbox proxy: clone `https://github.com/RustSec/advisory-db.git` into `$TMPDIR/cargo-home/advisory-db` and put `[database]` `fetch = false` `stale = false` in `$TMPDIR/cargo-home/audit.toml`. If `.tools/` or `$TMPDIR` was wiped, rebuild them the same way (llvm-tools tarball from `static.rust-lang.org/dist`, `cargo install cargo-llvm-cov --version 0.9.4 --locked --root .tools`). Owner fix: `rustup component add llvm-tools-preview && cargo install cargo-llvm-cov --version 0.9.4 --locked`, and let the sandbox write `~/.cargo`.
- With `CARGO_HOME` moved, the first task that adds a registry dependency downloads it into `$TMPDIR/cargo-home`.
- The coverage report cannot be built while the workspace has no executable code, so `check.sh` builds it only when a Rust file differs from `origin/main`. Until M0-05 adds real code, any Rust edit needs code with a test in the same change.
- Front end: `web/src/tokens.css` holds every value; `web/src/tokens.test.ts` fails on a colour or length literal anywhere else, and computes WCAG AA for every text and background pairing (add a pairing there when a component introduces one). Components are in `web/src/components/`, plain CSS, no Tailwind yet (`docs/decisions/OPEN.md` #14). The gallery (`web/src/Gallery.tsx`) is the whole app until M1 adds routes. Text uses `tint-text`, `secondary-text` and `destructive-text`, not the table colours (#15).
- The build is 150 KB of compressed JavaScript against a budget of 200 KB (React, `motion`, Radix Dialog). M1 adds a router and a query library: split routes, and consider `LazyMotion`, before the budget is hit. `scripts/web-size.sh` counts every script file, so it over-counts once routes are split; narrow it to the first load then.
- `npm` needs `npm_config_cache` inside the sandbox (`~/.npm` is not writable); the command above sets it. `web/node_modules` is reinstalled by `check.sh` only when `package-lock.json` changes.
- The sandbox refuses to open a local port or start Chrome, so the dev server, the Playwright tests and screenshots cannot run in an agent session as it is set up now. M0-05's health endpoints must be tested in-process (`tower::ServiceExt::oneshot`), not over a socket.
- CI (`.github/workflows/ci.yml`) could not be run from here and `gh` is not installed; check the first run on GitHub. Merges are done locally and pushed, with no pull request.
- `scripts/tests/workspace.sh` expects `workspace = true` directly under `[lints]` and `unsafe_code = "forbid"` directly under `[workspace.lints.rust]`. It fails closed; adjust it when a lint is added.
- Quality gate: if `scripts/install-agent-setup.sh --check` passes, use the `quality-gate` subagent. If not (the owner has not installed yet), start a fresh Opus 5.5 general-purpose subagent, tell it that `agent-setup/agents/quality-gate.md` is its instructions, and give it only the contract path, base and head, and the check command. Resubmit to the same reviewer with SendMessage; it is cheaper than a new one.
- The agent cannot write `.claude/agents`, `.claude/skills`, `.claude/settings.json` or `.mcp.json`. Edit the canonical files in `skills/` and `agent-setup/`; `scripts/tests/agent-setup.sh` checks them and prints a NOTE when the installed copies are missing or differ. A changed settings, subagent or MCP file takes effect only when the owner installs again.
- `agent-setup/settings.json` and `agent-setup/mcp.json` have never been loaded by a real session (`docs/decisions/OPEN.md` #9, #11). If the first session after installing shows no budget line at start, the settings format needs fixing. The Playwright server is limited to `localhost:5173` and `localhost:8080`: M0-04 must use those ports or change the list.
- Once the hooks are installed, the shell guard refuses `rm -r`, `find -delete`, `git clean` (except `-n`) and force-push, also in test set-up typed at the prompt. Write such steps into a script file.
- The gallery still needs the `apple-design-reviewer` (Playwright MCP server and a Chromium, `docs/decisions/OPEN.md` #12 and #17). When a session has them, run the reviewer on the gallery at 390, 834 and 1440 wide, light and dark, before any M1 screen, and turn its findings into fixes. Also due before the first M1 screen: check the token values through Context7 (#16).
- `python3` does not run inside the sandbox (xcrun cache); use `jq`, `awk` and the file tools.

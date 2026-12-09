# Status

Current milestone: **M0: foundations**. Next task: **M0-03** (section 9: `AGENTS.md`, skills, subagents, hooks, `.mcp.json`).

## M0: foundations

- [x] M0-01 Workspace with the crates in 7.1, compiling (quality gate PASS, 2026-12-09)
- [x] M0-02 `scripts/check.sh` and CI with audits and the crate-boundary check (quality gate PASS on the fifth review, 2026-12-09)
- [ ] M0-03 Section 9: `AGENTS.md`, process skills, `apple-ui`, `add-endpoint`, `db-and-migrations`, `test-strategy`, `security-review`; `quality-gate`, `apple-design-reviewer`, `user-simulator` subagents; hooks; `.mcp.json`
- [ ] M0-04 `tokens.css` and the first components in 10.3
- [ ] M0-05 Health endpoints, structured logging, error shape, feature flags
- [ ] M0-06 Docker image; two instances behind a balancer when the owner provides hosting

M0 acceptance (not yet met): `scripts/check.sh` passes from a clean clone; the quality gate rejects a deliberately broken change; the component gallery passes design review in light and dark.

## Later milestones

M1 onboarding and matches, M2 prepare and approve, M3 payments, M4 submission and practice, M5 employers and launch: not started. Task lists are in spec section 14.

## Notes for the next session

- `scripts/check.sh` now runs: format, clippy, crate boundaries, script tests, tests under coverage, doc tests, changed-line coverage (80%), `cargo audit`, `cargo deny`. It needs `cargo-llvm-cov`, `cargo-audit`, `cargo-deny`, `jq`.
- **Running it inside the agent sandbox.** The sandbox cannot write `~/.cargo` or `~/.rustup`, so the coverage tools live in the git-ignored `.tools/` (`docs/decisions/OPEN.md` #7). Run it as:
  `T=$PWD/.tools; B=$T/dl/llvm-tools-1.100.1-x86_64-apple-darwin/llvm-tools-preview/lib/rustlib/x86_64-apple-darwin/bin; CARGO_HOME=$TMPDIR/cargo-home PATH=$T/bin:$PATH LLVM_COV=$B/llvm-cov LLVM_PROFDATA=$B/llvm-profdata scripts/check.sh`
  `cargo audit` cannot fetch through the sandbox proxy: clone `https://github.com/RustSec/advisory-db.git` into `$TMPDIR/cargo-home/advisory-db` and put `[database]` `fetch = false` `stale = false` in `$TMPDIR/cargo-home/audit.toml`. If `.tools/` or `$TMPDIR` was wiped, rebuild them the same way (llvm-tools tarball from `static.rust-lang.org/dist`, `cargo install cargo-llvm-cov --version 0.9.4 --locked --root .tools`). Owner fix: `rustup component add llvm-tools-preview && cargo install cargo-llvm-cov --version 0.9.4 --locked`, and let the sandbox write `~/.cargo`.
- With `CARGO_HOME` moved, the first task that adds a registry dependency downloads it into `$TMPDIR/cargo-home`.
- The coverage report cannot be built while the workspace has no executable code, so `check.sh` builds it only when a Rust file differs from `origin/main`. Until M0-05 adds real code, any Rust edit needs code with a test in the same change.
- `check.sh` fails on purpose as soon as `web/package.json` exists: M0-04 must add the TypeScript checks (format, lint, type-check, tests, `npm audit`) in the same change.
- CI (`.github/workflows/ci.yml`) could not be run from here and `gh` is not installed; check the first run on GitHub. Merges are done locally and pushed, with no pull request.
- `scripts/tests/workspace.sh` expects `workspace = true` directly under `[lints]` and `unsafe_code = "forbid"` directly under `[workspace.lints.rust]`. It fails closed; adjust it when a lint is added.
- There is no `quality-gate` agent file yet (M0-03). Until then the review runs a fresh Opus 5.5 subagent briefed with the section 9.3 rules (`docs/decisions/OPEN.md` #3).
- The sandbox blocks writes to `.claude/settings.json`, `.claude/skills` and `.claude/hooks`; M0-03 needs those, so the owner may have to allow them or apply those files by hand.

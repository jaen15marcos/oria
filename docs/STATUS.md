# Status

Current milestone: **M0: foundations**. Next task: **M0-02** (`scripts/check.sh` and CI with audits and the crate-boundary check).

## M0: foundations

- [x] M0-01 Workspace with the crates in 7.1, compiling (quality gate PASS, 2026-12-09)
- [ ] M0-02 `scripts/check.sh` and CI with audits and the crate-boundary check
- [ ] M0-03 Section 9: `AGENTS.md`, process skills, `apple-ui`, `add-endpoint`, `db-and-migrations`, `test-strategy`, `security-review`; `quality-gate`, `apple-design-reviewer`, `user-simulator` subagents; hooks; `.mcp.json`
- [ ] M0-04 `tokens.css` and the first components in 10.3
- [ ] M0-05 Health endpoints, structured logging, error shape, feature flags
- [ ] M0-06 Docker image; two instances behind a balancer when the owner provides hosting

M0 acceptance (not yet met): `scripts/check.sh` passes from a clean clone; the quality gate rejects a deliberately broken change; the component gallery passes design review in light and dark.

## Later milestones

M1 onboarding and matches, M2 prepare and approve, M3 payments, M4 submission and practice, M5 employers and launch: not started. Task lists are in spec section 14.

## Notes for the next session

- `scripts/check.sh` is a bootstrap (format, clippy, tests, workspace shape). M0-02 adds audits, the crate-boundary check, coverage and CI.
- `scripts/tests/workspace.sh` expects `workspace = true` directly under `[lints]` and `unsafe_code = "forbid"` directly under `[workspace.lints.rust]`. It fails closed; adjust it when a lint is added.
- There is no `quality-gate` agent file yet (M0-03). Until then the review runs a fresh Opus 5.5 subagent briefed with the section 9.3 rules (`docs/decisions/OPEN.md` #3).
- The sandbox this session ran in blocks writes to `.claude/settings.json` and `.claude/skills`; M0-03 needs those, so the owner may have to allow them or apply those files by hand.
- `gh` is not installed; merges are done locally and pushed, with no pull request.

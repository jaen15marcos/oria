# Open decisions for the owner

Each entry: what was chosen (the safest reversible option), the alternative, and where it lives. Spec section 15 items are added here as the code that depends on them is built.

## Decisions taken without the owner

| # | Date | Topic | Chosen | Alternative | Where |
|---|---|---|---|---|---|
| 1 | 2026-12-09 | Crate named `http` | Kept the spec's name (7.1). It shares a name with the registry crate `http` that `axum` pulls in. Cargo allows this, but `cargo -p http` will be ambiguous once `axum` is added and needs a path or version qualifier, and code inside the crate reaches the registry crate through `axum::http`. | Rename the package (for example `web`), which departs from the spec | `crates/http/Cargo.toml` |
| 2 | 2026-12-09 | Session cost reading | `/cost` cannot be run by the agent in a headless session, so `docs/budget.md` records an estimate per task, marked as such. The owner's stated total at session start is taken as authoritative. | Owner pastes the real figure after each session | `docs/budget.md` |
| 3 | 2026-12-09 | Quality gate before M0-03 | Until `.claude/agents/quality-gate.md` exists, the review step uses a fresh Opus 5.5 subagent given the section 9.3 rules, the contract and the diff. | Skip review until M0-03 (rejected: the gate is never skipped) | `docs/tasks/M0-01.md` |

## OWNER CONFIRM items built so far

None yet.

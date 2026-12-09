# Open decisions for the owner

Each entry: what was chosen (the safest reversible option), the alternative, and where it lives. Spec section 15 items are added here as the code that depends on them is built.

## Decisions taken without the owner

| # | Date | Topic | Chosen | Alternative | Where |
|---|---|---|---|---|---|
| 1 | 2026-12-09 | Crate named `http` | Kept the spec's name (7.1). It shares a name with the registry crate `http` that `axum` pulls in. Cargo allows this, but `cargo -p http` will be ambiguous once `axum` is added and needs a path or version qualifier, and code inside the crate reaches the registry crate through `axum::http`. | Rename the package (for example `web`), which departs from the spec | `crates/http/Cargo.toml` |
| 2 | 2026-12-09 | Session cost reading | `/cost` cannot be run by the agent in a headless session, so `docs/budget.md` records an estimate per task, marked as such. The owner's stated total at session start is taken as authoritative. | Owner pastes the real figure after each session | `docs/budget.md` |
| 3 | 2026-12-09 | Quality gate before M0-03 | Until `.claude/agents/quality-gate.md` exists, the review step uses a fresh Opus 5.5 subagent given the section 9.3 rules, the contract and the diff. | Skip review until M0-03 (rejected: the gate is never skipped) | `docs/tasks/M0-01.md` |
| 4 | 2026-12-09 | Toolchain pin | Rust 1.100.1 is pinned in `.github/workflows/ci.yml`, not in a `rust-toolchain.toml`. A toolchain file makes `rustup` install missing components on every `cargo` call, which the development sandbox blocks (it cannot write `~/.rustup`). | Add `rust-toolchain.toml` once the owner has installed `llvm-tools-preview`, so local and CI cannot drift | `.github/workflows/ci.yml` |
| 5 | 2026-12-09 | Licence allow-list | `deny.toml` allows permissive licences only (MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Unicode-3.0, Zlib). Anything else, including MPL-2.0, fails the check until the owner allows it. | Allow weak copyleft (MPL-2.0) up front | `deny.toml` |
| 6 | 2026-12-09 | `admin` crate boundary | Spec 7.1 gives `admin` "read access to all". The boundary check lets it depend on every crate except `http`; nothing may depend on `http`, and only `http` may depend on `admin`. | A narrower list once the owner console exists | `scripts/boundaries.sh` |
| 7 | 2026-12-09 | Check tools on the development machine | The sandbox refused to install into `~/.cargo` and `~/.rustup`, so `cargo-llvm-cov` 0.9.4 and the `llvm-tools` 1.100.1 component live in the git-ignored `.tools/` and `CARGO_HOME` points at `$TMPDIR/cargo-home` when the agent runs `scripts/check.sh` (exact command in `docs/STATUS.md`). `cargo audit` cannot fetch its database through the sandbox proxy (certificate error), so locally it reads a copy cloned with `git`; CI fetches it normally. | Owner runs `rustup component add llvm-tools-preview` and `cargo install cargo-llvm-cov --version 0.9.4 --locked`, and lets the sandbox write `~/.cargo` | `docs/STATUS.md` |

## OWNER CONFIRM items built so far

None yet.

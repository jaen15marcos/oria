# <id>: <title, copied from the milestone line>

## Goal

One or two sentences: what exists after this task that did not exist before, and which spec section asks for it.

## Acceptance tests

Numbered. Each one names the test file or the command that decides it, and what it proves.

1. `<test file or command>` passes. It proves ...
2. `scripts/check.sh` passes.

## Out of scope

What a reader might expect here that this task does not do, and which task does it.

## Plan

1. Tests first: ...
2. ...
3. Run `scripts/check.sh`; quality-gate review; merge; push; update `docs/STATUS.md` and `docs/budget.md`.

## Assumptions

Each assumption, the safest reversible reading chosen, and whether it is logged in `docs/decisions/OPEN.md`.

## OWNER CONFIRM items

Each one, the config value it sits behind, and its default. "None" if none.

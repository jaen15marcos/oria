---
name: budget-check
description: Use when a session starts, before starting any task, and after shipping one. Reads the spend so far, applies the stop rules written at the top of docs/budget.md and appends the task's cost to docs/budget.md.
---

# Budget check

The limit and two thresholds are written at the top of `docs/budget.md`; the session-start hook prints them with the running total. The owner sets them. Never change them.

## Steps

1. At session start, read the top of `docs/budget.md` and its last row. The owner's figure for this session, if given, replaces the running total.
2. Before a task: if the total is at or past the first threshold, start no new task.
3. At or past the second threshold: finish or revert so `main` passes `scripts/check.sh`, write `docs/HANDOFF.md` (finished, half-done and where, the next three tasks), commit, push, stop.
4. After a task: append one row (date, task id, cost, running total, a short note). Mark estimates "est.".

## Excuses, answered

| Excuse | Answer |
|---|---|
| "The next task is small." | Costs are estimates and tasks grow. The first threshold is where no new task starts. |
| "The hand-off can wait." | At the second threshold the hand-off is the work. |
| "One more hardening task first." | Hardening the spec does not list needs a reason in the contract; product tasks come first. |

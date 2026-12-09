---
name: budget-check
description: Use when a session starts, before starting any task, and after shipping one. Reads the spend so far, applies the stop rules of spec 1.4 (US$70 model switch, US$90 no new task, US$95 hand-off) and appends the task's cost to docs/budget.md.
---

# Budget check

## Overview

The owner has US$100 of credits, usable until Friday 11 December 2026. Building ends when they are spent. The budget is a hard limit, and stopping cleanly is the third most important thing in the project.

## When to use

- At session start, before choosing a task.
- After shipping a task.
- Whenever a task turns out much larger than planned (a third gate failure, a new dependency chain).

## Steps

1. **Find the total.** The owner's figure in the session instruction wins. Otherwise use `/cost` for this session plus the last running total in `docs/budget.md`. If neither can be read, estimate and mark the figure "est.".
2. **Apply the rules, highest first.**

   | Running total | Do |
   |---|---|
   | US$95 or more | Stop building. Write `docs/HANDOFF.md`: what is finished, what is half-done and where, open OWNER CONFIRM items, the next three tasks. Commit, push, stop |
   | US$90 or more | Start no new task. Finish or revert the current one so `main` passes `scripts/check.sh` |
   | US$70 or more | The main session runs on Opus 5.5 (`/model claude-opus-5-5`) and stays there. Record the switch in `docs/budget.md` |
   | Below US$70 | The main session runs on Fable 5.2. Subagents always run on Opus 5.5 |

3. **Before a new milestone,** compare what is left with what the milestone's tasks have been costing. Never start a milestone you cannot finish. Prefer hardening what exists.
4. **After a task,** append one row to the table in `docs/budget.md`: date, task id, cost, running total, and a note splitting build from quality gate. The split to aim for is about 70% building, 15% quality gate, 10% user simulation, 5% reserve.
5. **If the provider refuses a request for lack of credit, do not retry. Stop.**

Keep spend down: load only the files a task needs, use the Explore subagent for searches, never paste large logs into the main session, and resubmit to the same gate reviewer instead of starting a new one.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "I am at US$89.50 and the next task is small." | Costs are estimates and tasks grow. The US$90 line is where no new task starts. |
| "The hand-off file can wait until the task is done." | At US$95 the task is finished or reverted, and the hand-off is the work. |
| "I cannot read `/cost`, so I will skip the row." | Write an estimate and mark it "est.". A missing row hides spend from the next session. |
| "Fable is better at this task, I will switch later." | The switch at US$70 is the owner's decision. |

## Red flags

- A session that ships a task and leaves `docs/budget.md` unchanged.
- A running total that goes down without a "owner's figure" row explaining it.
- A new milestone started with less left than the previous milestone cost.

## Verify

- The last row of `docs/budget.md` names the task just shipped.
- `scripts/hooks/session-start.sh < /dev/null` prints the same running total as that row.

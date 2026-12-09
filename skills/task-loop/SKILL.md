---
name: task-loop
description: Use when starting, continuing or finishing any build task in this repository. The six-step lifecycle of spec 1.3 (define, plan, build, verify, review, ship) with the task contract template and what each step must leave behind.
---

# Task loop

## Overview

Every task goes through six steps, and each step leaves a file or a result behind, so the next session and the quality gate can see what was done without trusting anyone's memory. One task per session. `main` is always deployable.

## When to use

At the start of every session, once `docs/STATUS.md`, `docs/lessons.md` and `docs/budget.md` have been read and `budget-check` allows a new task. The task is the first unticked line of the current milestone in `docs/STATUS.md`.

## Steps

1. **Define.** Copy `contract-template.md` (beside this file) to `docs/tasks/<id>.md` and fill it in. Acceptance tests are things a command can decide. If the task is large or unclear, run `surface-assumptions` now.
2. **Plan.** In the contract, list the files you expect to touch and the order of work. Create the branch (`git-workflow`).
3. **Build.** Write the acceptance tests first and see them fail for the right reason. Then write the smallest code that makes them pass. Commit in small steps.
4. **Verify.** Run `scripts/check.sh` yourself and read the output to the end. A failure is fixed or reported, never hidden.
5. **Review.** Start the `quality-gate` subagent with exactly three things: the path of the contract, the base and head commits of the diff, and the command that runs the checks. Do not give it your opinion of the work. It answers PASS or FAIL.
   - FAIL: fix every finding (`guardrail-from-finding`: a failing test first), commit, and resubmit to the same reviewer. You may not merge and you may not argue.
   - Also start `apple-design-reviewer` if a screen changed, and `security-reviewer` if the task touches auth, billing, uploads, the gateway or `apply`.
6. **Ship.** Merge to `main` with a merge commit, push, tick the task in `docs/STATUS.md` with the date and the gate result, name the next task there, and append the spend to `docs/budget.md` (`budget-check`).

If something broke on the way, add one line to `docs/lessons.md`: what went wrong, and the rule, test or hook that now prevents it (`debug-reproduce-first`).

## Excuses, answered

| Excuse | Answer |
|---|---|
| "The task is tiny, it needs no contract." | The contract is what the gate reviews against. A tiny task has a tiny contract. |
| "I will write the tests after, the code is obvious." | A test written after the code tests what the code does, not what the task needs. |
| "The gate's finding is wrong." | You may not argue with it. If the contract was wrong, change the contract, say so in the commit, and resubmit. |
| "check.sh fails for a reason unrelated to my change." | Then `main` is broken, which is the first thing to fix. Reproduce it on `main` and fix it there. |
| "There is budget left, I will start the next task too." | One task per session. Stop after shipping. |

## Red flags

- An acceptance test that says "works" or "looks right" with no command.
- A diff that touches files the plan did not name, with no line in the contract saying why.
- A check that was edited in the same change that it was failing in.
- `docs/STATUS.md` ticked before the gate said PASS.

## Verify

- `docs/tasks/<id>.md` exists and every acceptance test in it names a command or a test file.
- `scripts/check.sh` ends with `check.sh: all checks passed` on the merged `main`.
- The gate's last answer for this task is PASS, and `docs/STATUS.md` says so.
- `docs/budget.md` has a line for the task.

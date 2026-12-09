---
name: debug-reproduce-first
description: Use when anything breaks - a failing test, a bug, a quality-gate or simulation finding, a production failure. Reproduce it in a test first, then fix it, confirm the test passes, and write the lesson in docs/lessons.md.
---

# Debug: reproduce first

## Overview

A bug that is fixed without a test that failed first is a bug that is guessed to be fixed. The order is fixed: reproduce, fix, confirm, write the lesson.

## When to use

Whenever observed behaviour differs from the contract, the spec or a test: a red `scripts/check.sh`, a FAIL from a reviewer, a finding in `docs/sim/`, an error report.

## Steps

1. **State the failure** in one sentence: input, what happened, what should have happened.
2. **Reproduce it in a test** at the lowest level that shows it (unit test beside the code, script test in `scripts/tests/`, integration test, or an end-to-end test). Run it and see it fail with the failure from step 1, not a different one.
3. **Find the cause**, not the symptom. Read the code path; add a temporary log if needed and remove it afterwards.
4. **Fix the cause** with the smallest change. If the same class of bug can occur elsewhere, test and fix the class (see the first line of `docs/lessons.md` for what happens otherwise).
5. **Confirm:** the new test passes and `scripts/check.sh` passes.
6. **Write the lesson:** one line in `docs/lessons.md` with the date and task: what went wrong, and the rule, test or hook that now prevents it. For a model-task failure, also add a case to `evals/<task>/`.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "I can see the bug, a test is a formality." | The test is what stops it returning, and what proves the fix to the gate. |
| "It cannot be reproduced in a test." | Then narrow it until it can: a script, a recorded input, a property test. If it still cannot, say so in the lesson and add the logging that would catch it next time. |
| "The test fails for another reason, but close enough." | A test that fails for another reason will pass for another reason. |
| "I will loosen the assertion so it passes." | Never weaken a check to make a build pass. |

## Red flags

- A fix commit with no test in it.
- A test that passed before the fix.
- A third fix for the same kind of finding: stop and fix the class, not the instance.
- A `sleep`, a retry or a wider timeout added as the fix.

## Verify

- `git log` shows the failing test committed with or before the fix.
- Reverting the fix alone makes the new test fail.
- `docs/lessons.md` has a new line.

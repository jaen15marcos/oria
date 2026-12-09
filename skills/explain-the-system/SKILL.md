---
name: explain-the-system
description: Use when a milestone's last task has shipped, or when the owner asks what was built. Writes a plain-language account for the owner of what exists, why it was built that way, what is not done and what they must decide.
---

# Explain the system

## Overview

The owner did not watch the work. After each milestone they get one document they can read in ten minutes and act on. It is written for a person who knows the product and has not read the code.

## When to use

After the last task of a milestone passes the gate, before the next milestone starts. Also on request.

## Steps

1. Gather facts only from the repository: `docs/STATUS.md`, the contracts in `docs/tasks/`, `docs/decisions/OPEN.md`, `docs/lessons.md`, `docs/budget.md`, `docs/sim/`. Do not write from memory of the session.
2. Write `docs/explain/<milestone>.md` with these parts, in this order:
   - **What you can do now.** Things the owner can run or open, each with the exact command or address.
   - **What was built.** One short paragraph per task: what it is and the one design choice that matters, with the reason.
   - **What is not done.** Anything the milestone lists that is missing, partly done, or waiting for the owner, said plainly.
   - **Decisions waiting for you.** The open rows of `docs/decisions/OPEN.md`, each with what was chosen and what changing it would cost.
   - **What went wrong and what prevents it now.** From `docs/lessons.md`.
   - **Cost.** Spend for the milestone and what is left.
3. Use whole sentences and the words the owner uses. Define a technical term the first time, or do not use it. No internal task shorthand without its meaning.
4. Check every command and path in the document by running or opening it.
5. Commit it with the milestone's last task or as its own small commit.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "STATUS.md already says it." | STATUS is a checklist for agents. This is an account for a person. |
| "Listing what is not done looks bad." | The owner plans on it. A gap found later costs more. |
| "The budget is tight." | This is one short file. Skipping it leaves the owner unable to decide anything. |

## Red flags

- A claim with no file, command or test behind it.
- "Should work", "mostly", "essentially" in place of what was measured.
- A command in the document that was not run.

## Verify

- Every command and path in `docs/explain/<milestone>.md` exists and works.
- Each unticked or partly done line of the milestone in `docs/STATUS.md` appears under "What is not done".

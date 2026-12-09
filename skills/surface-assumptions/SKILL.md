---
name: surface-assumptions
description: Use when a task is large or unclear, touches an OWNER CONFIRM item, or needs a decision that belongs to the owner (dependency, price, limit, model route, compliance switch). Lists every assumption in the task contract, picks the safest reversible option and logs open ones in docs/decisions/OPEN.md without waiting for an answer.
---

# Surface assumptions

## Overview

The owner is not available during a session and must not be asked. An unclear point is therefore decided by the agent, in writing, in the safest reversible way, where the owner will find it later. A hidden assumption is the expensive kind: it is found in review or in production.

## When to use

Before the first edit of a task when any of these is true: the spec is silent or reads two ways; the task touches something marked OWNER CONFIRM or OWNER SET; a dependency outside spec section 8 looks necessary; a price, limit, model route or section 12 switch is involved; the task touches more than one crate.

## Steps

1. Read the spec sections the task cites, and nothing else yet.
2. Write every assumption you are about to make under "Assumptions" in `docs/tasks/<id>.md`. Include the dull ones: units, time zones, what "applied", "active" or "closed" means, what happens on empty input.
3. For each, name the alternatives and choose the **safest reversible** one:
   - behind a config value or feature flag rather than hard-coded;
   - off rather than on; refuse rather than allow; ask the candidate rather than guess;
   - no new dependency rather than one;
   - never a change to a section 12 default.
4. For each assumption that is really the owner's decision, add a row to `docs/decisions/OPEN.md`: date, topic, what was chosen, the alternative, where it lives. OWNER CONFIRM items also go in the list at the bottom of that file and in the pull request.
5. Carry on with the task. Do not wait and do not use the AskUserQuestion tool.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "It is obvious what the owner meant." | Then writing it down costs one line. If the owner reads it and disagrees, it was not obvious. |
| "I will ask, it is quicker." | The owner is not there, and the spec forbids stopping to ask. |
| "The reversible option is more work." | A config value is a few lines. Rebuilding after a wrong guess is a task. |
| "This default in section 12 is clearly wrong." | Never change a section 12 default. Log it. |

## Red flags

- A constant in code for something the spec calls OWNER CONFIRM or OWNER SET.
- An "Assumptions" section that is empty on a task touching money, consent, or another user's data.
- A new entry in `Cargo.toml` or `package.json` with no row in `docs/decisions/OPEN.md` and no `add-dependency` record.

## Verify

- Every OWNER CONFIRM item the task builds has a config value, a default and a row in `docs/decisions/OPEN.md`.
- `git diff main -- docs/decisions/OPEN.md` shows the rows added by this task.

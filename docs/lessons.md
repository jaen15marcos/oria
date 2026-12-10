# Lessons

Rules learned the hard way. Read at the start of every session; add one line when a mistake teaches a new rule. The dated stories behind the first rules are in git history (`git log -p docs/lessons.md`).

1. A check never parses human-formatted tool output for identifiers, and never passes on "nothing matched" without proving there was something to match.
2. A guard is written from the effect it prevents, not from one spelling of it; an exception to a guard matches only inside the command it excuses.
3. Test the hard path, not only the easy one: both of two shared states, NaN and empty inputs, every pairing a claim says "every" about.
4. A test that captures logs or process state is run alone through a name filter, several times, before it is trusted.
5. A "never logged" claim is tested against everything the process writes: standard output, standard error, the log.
6. Under `set -euo pipefail`, a `grep` that finds nothing inside `$(...)` ends the script: give expected misses `|| true`.
7. Look at the result of every step, including edits made by a script; a test that has only ever passed proves little.
8. `jsdom` is not a browser: anything visual or policy-related (focus rings, layout, content security policy) is checked in a real browser before it ships.
9. Documentation is written after the fact it describes, in the same change: never say "is recorded in X" before X says it.
10. Build the feature the milestone asks for before hardening around it; tooling that is not in the spec needs a reason in the task contract.
11. Code that reads the outside world (job boards, files people upload, model answers) is tried on the real thing before it is called done: recorded fixtures missed five problems the live boards showed in one run (LOG #70).

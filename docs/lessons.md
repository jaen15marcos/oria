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
12. Text from outside is never sliced by byte position: take characters, or use `get`. A reader of outside data gets a test that feeds it thousands of awkward inputs (`hostile.rs`); two crashes that fixtures and the live boards had both missed were found that way in a minute.
13. A screen is judged by looking at it: screenshots of every state at phone and desktop width, light and dark, side by side. Three layout jumps, two invisible fields and a home screen crowded with account controls had all passed their tests.
14. A feature that calls a model is run end to end against a stand-in server that answers well, badly and not at all, before it is called done. Scripted answers in unit tests had passed while a provider outage told people their CV was unreadable.
15. Text from outside that goes into a prompt goes through `ai::as_data`; what a model writes for a person to read is checked for markup and links before it is stored.
16. A CSS feature the build rewrites for older browsers (`light-dark()`) is checked in the built files, not only in the source: the fallback resolved colours on the element that declared them, so a dark part of a light page stayed light while every test passed.
17. A layout is looked at at every width the owner named (390, 768, 1024, 1440), not two: a pair of cards was clipped at 768 and ran off the page at 1024 while 390 and 1440 were fine.
18. A page is also looked at with the reader's text at twice its size: a label that may not wrap, or a column that may grow, is cut off where `overflow` hides it, and no width test shows it.
19. After a migration, the whole suite is run, not the new test alone: a migration that adds rows (a flag) broke a test in another file that counted every row of that table. And a test's fixture names the rows it made.
20. A sentence in a doc that says "all" or "every" is checked by a test or not written: the data map said the download held everything while three tables were missing from it.
21. A test that passes on one machine can depend on that machine's speed. When a fault of that kind is fixed in one test, the helper every test shares is fixed, not the one test: the slow-migration warning was first handled by moving one test's log capture, and the next test written the same way failed on the owner's Mac.
22. A grid column with no size takes the widest thing in it: a native choice, a one-word title or a long link then pushes the whole screen wider at large text. A screen's column is `minmax(0, 1fr)`, and each new screen is measured at 320 wide with text doubled before it is called done.
23. A reset that is more specific than the rules written after it wins over them without a word: resets go in `:where()`.
24. A check that reads, then writes (a count before an insert, an insert after a select) is a race the moment two requests arrive together: the write itself settles it (`ON CONFLICT`), or the check is made under a lock. Race tests run on several threads and look at what was stored.
25. Anything that grows with use (the month's model calls, a table read by a column with no index) is measured at fifty times today's size before it is called fast.
26. A test of a process-wide limit uses a limit of its own: other tests share the process and take turns from the real one.
27. A permission is checked on every action that needs it, not on the first one only: a pending membership could edit and close a company's live roles because only publishing asked whether it was verified. A test signs in as each kind of member and tries every route.
28. A reader of a published standard (robots.txt, JSON-LD) is tested against the standard's own cases, one by one, not against a reading of it: a prefix rule that looked cautious allowed five things RFC 9309 refuses.
29. A printed page is checked by reading the PDF back, not by asking whether its elements are visible: the tailored CV's sheet sizes its type from its own width, sat in a box sized to its content, had no width, and printed nothing, while every test and the "visible" check passed.

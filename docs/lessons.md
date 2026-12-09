# Lessons

One line per mistake: what went wrong, and the rule, test or hook that now prevents it. Read at the start of every session.

- 2026-12-09 (M0-02): the changed-line coverage check parsed paths out of `git diff` text, so a `diff.noprefix` setting or a file name with a space made it report "ok" with untested code. Rule: a check never parses human-formatted tool output for identifiers and never passes on "nothing matched" without proving there was nothing to match. A second review found the same class again (`diff.interHunkContext` merged hunks and counted unchanged lines; `GIT_LITERAL_PATHSPECS` emptied the file list). Second rule: a script that reads git output pins every option it relies on and unsets the environment that changes it. `scripts/tests/coverage.sh` now runs with `diff.noprefix`, `diff.interHunkContext`, `GIT_LITERAL_PATHSPECS`, paths with spaces, an empty report and a tab in a path.

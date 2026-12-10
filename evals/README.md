# Test sets (spec 6.3)

One folder per model task. Each case is a pair: the input, and what a correct answer holds, labelled or approved by the owner. A task's set needs 50 to 100 cases before a route or prompt change can be judged by it; until then the cases here are **drafts** (written by an agent, `"approved": false`) that show the format.

| Task | Folder | Measure |
|---|---|---|
| CV into evidence profile (`ai::Task::ParseCv`, prompt in `crates/profile/src/cv.rs`) | `cv-parse/` | Exact match of employers, titles and dates; no line that is not in the CV |
| Rank and write reasons (`ai::Task::RankAndReason`, prompt in `crates/matching`) | `ranking/` | Relevance at 10 against the owner's labels; every reason names a fact from the profile and one from the posting |

Every production failure becomes a new case (spec 6.3). The runner that scores a set against a live route is the next step once the owner has labelled the first 50 cases.

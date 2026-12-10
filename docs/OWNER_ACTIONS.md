# Owner actions

Only what needs a human: accounts, passwords, payments, legal text, design taste. Everything else the agent does itself (`docs/OWNER_ANSWERS.md`, "Full access"). The numbers are rows of `docs/decisions/OPEN.md`.

## Design taste

1. Open the component gallery: `cd web && npm ci && npm run dev`, then `http://localhost:5173`. The Appearance control at the top switches light and dark. It is your notes (`docs/OWNER_DESIGN_NOTES.md`) applied to the first components, and it passed the design review on 2026-12-09.
2. Say whether these readings of your notes are right:
   - #40: the app's bars (collapsing title bar, tab bar, sidebar) stay a light material in light mode. Your measured black bar is kept for the marketing navigation of the landing page.
   - #41: your 14 px and 12 px replace the spec's 15 px and 13 px. The large sizes (34, 28, 22, 20) keep the system font's own tracking, because the notes give none for them.
   - #42: no shadows on content; the sheet, the toast and the segmented control's thumb keep a subtle one.
   - #43: light and dark are written with `light-dark()`, which browsers from 2024 on understand. Older ones get no colours.
   - #44: dark links `#2997ff` (you marked it as not measured); the toast in dark stands on `#2c2c2e`.

## Running the build

3. Run one build loop at a time. On 2026-12-09 a session of the loop that was stopped lived on beside the new one (#45). Before starting `build.sh` again, check with `pgrep -fl "claude -p"`.
4. The agent cannot read CI. The git credential on this machine may push, but GitHub refuses it the Actions, check-run and status endpoints ("Resource not accessible by personal access token"). Give the token "Actions: read" and "Commit statuses: read" on the repository, or paste the failing lines of a red run into `docs/OWNER_ANSWERS.md` (the place for them still says "PASTE THE LINES HERE").
5. `.claude/settings.json` (installed) has no Stop hook; `agent-setup/settings.json` (canonical) has one. Say which is meant (#38).

## Accounts and decisions

6. The database connection trusts the operating system's certificates (#37). Confirm, or name the certificate authority of the host you choose.
7. Hosting for the two instances behind a balancer (spec 6.4, #28), the product name and domain (spec 15.7).
8. Everything in spec section 15 is still open; M1 builds around each with a config value.

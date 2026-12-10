# Owner actions

Only what needs a human: accounts, passwords, payments, legal text, design taste. Agents add a line here when they need one, and do everything else themselves. Numbers are rows of `docs/decisions/LOG.md`. None of these blocks M1.

## Decisions taken for you (confirm or change)

- #40 to #44, design: the app's bars stay light in light mode (the measured black bar is for the marketing pages); 14 and 12 px replace the spec's 15 and 13; subtle shadows only on sheets, toasts and the segmented control; colours written with `light-dark()` (browsers from 2024 on); dark links `#2997ff`. Look at the gallery: `cd web && npm ci && npm run dev`, then http://localhost:5173.
- #46, `Strict-Transport-Security` for one year on this host.
- #47, the content security policy allows inline `<style>` elements (needed by the sheet's scroll lock).
- #49, the origin check lets through a request with neither `Origin` nor `Sec-Fetch-Site` (old browsers, non-browser clients).
- #52, sign-up answers 409 when an address already has an account (reveals that it is registered, until email sending exists).
- #53, five failed sign-ins lock an address for 15 minutes (someone who knows the address can keep it locked).
- #37, the database connection trusts the operating system's certificate authorities.

## Things only you can do

1. Hosting for the two instances behind a balancer (spec 6.4), the product name and domain (spec 15.7). The server's database user must not be a superuser or have `BYPASSRLS`, or row-level security does nothing (#55).
2. To let agents read CI results: give the GitHub token "Actions: read" on this repository.
3. Everything else in spec section 15 (prices, waiver text, quotes, avatar art, test-set labels). M1 builds around each with a config value.
4. Run one build loop at a time (`pgrep -fl "claude -p"` before starting `build.sh`).

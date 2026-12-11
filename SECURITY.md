# Security

## Reporting a problem

If you find a way to read or change another person's data, to sign in as someone else, to make the product spend money, or to make it run something it should not, please tell us privately before telling anyone else.

- Write to **the address the owner sets here before launch** (`docs/OPEN_DECISIONS.md`, D-06). Until then, open a GitHub security advisory on this repository ("Report a vulnerability" under the Security tab), which is private.
- Say what you did, what happened and what you expected. A request and its answer are enough; you do not need a full exploit.
- Please do not test against other people's accounts, and do not run anything that floods the service.

We will answer within five working days, tell you what we found, and tell you when it is fixed.

## What is in place

This is a short map for a reviewer; the code and its tests are the authority.

- **Accounts:** passwords are stored as Argon2id hashes; sessions are random tokens of which only a hash is stored, in a cookie that scripts cannot read, for 30 days. Five failed sign-ins lock an address for 15 minutes.
- **One person's data:** every table with personal data has row-level security in PostgreSQL; the server's database user cannot bypass it, and every request runs as the signed-in person.
- **Requests:** a request that changes something is refused when it comes from another origin. The content security policy allows scripts, styles, fonts and connections from our origin only.
- **Files people upload:** a CV is read in a separate process with limits on its time, memory and files; its text is treated as data, never as instructions, when it goes to a model.
- **What a model writes:** a reason is refused if it names an employer or a role that is not in the person's CV or the posting, or carries markup or a link.
- **Secrets:** none in the repository, a prompt, a log or a commit; the model key is a secret type that prints as `[REDACTED]`, and a test fails on any log line that carries one.
- **Money:** a ceiling per person per day and per month for the product stops model spending.

`docs/DATA_MAP.md` says what is kept, for how long, and what leaves the server.

# The rules of scripts/sql-lint.sh for one Rust file on standard input. LABEL (environment) is the
# name printed in messages. Exit status 1 when a rule is broken.
#
# Pass 1 is a lexer: it copies the code and leaves out comments and the contents of literals, so
# no rule ever reads text that is not code. In its output a string literal is one `"`, a character
# literal is `0`, a comment is a space.
# Pass 2 applies the rules (docs/tasks/M0-08.md) to that output.

function fail(line, message) {
  printf "FAIL sql-lint: %s:%d: %s\n", ENVIRON["LABEL"], line, message
  bad = 1
}

# The line of the code text that character `at` is on.
function line_of(at,    before) {
  before = substr(code, 1, at - 1)
  return gsub(/\n/, "", before) + 1
}

BEGIN {
  quote = sprintf("%c", 39)
  state = "code"
  split("query query_as query_scalar query_with query_as_with query_scalar_with", names, " ")
  for (n in names) query_function[names[n]] = 1
  # Paths under `sqlx::` that carry no SQL text. An item of one (`Error::RowNotFound`) is allowed too:
  # of those, only the methods refused below take SQL as text. The hidden `Transaction::begin` takes
  # an `SqlStr`, which cannot be made from a built string without a name that is not on this list.
  split("Error FromRow PgConnection PgPool Postgres Row Transaction migrate! postgres::PgPoolOptions", allowed, " ")
}

{
  # Rust skips a first line that starts with `#!` unless it is an attribute, so it is not code.
  if (NR == 1 && $0 ~ /^#!/ && $0 !~ /^#!\[/) fail(1, "a first line that starts with `#!` and is not `#![`: Rust skips it, this lint cannot")
  text = $0
  length_of_line = length(text)
  out = ""
  i = 1
  while (i <= length_of_line) {
    c = substr(text, i, 1)
    two = substr(text, i, 2)
    if (state == "string") {
      if (c == "\\") { i += 2; continue }
      if (c == "\"") state = "code"
      i++
      continue
    }
    if (state == "raw") {
      if (substr(text, i, length(raw_end)) == raw_end) { state = "code"; i += length(raw_end); continue }
      i++
      continue
    }
    if (state == "comment") {
      if (two == "/*") { depth++; i += 2; continue }
      if (two == "*/") {
        depth--
        if (depth == 0) { state = "code"; out = out " " }
        i += 2
        continue
      }
      i++
      continue
    }
    if (two == "//") break
    if (two == "/*") { state = "comment"; depth = 1; i += 2; continue }
    if (c == "\"") { state = "string"; out = out "\""; i++; continue }
    if (c == "r" && match(substr(text, i + 1), /^#*"/)) {
      state = "raw"
      raw_end = "\"" substr(text, i + 1, RLENGTH - 1)
      out = out "\""
      i += 1 + RLENGTH
      continue
    }
    if (c == quote) {
      if (substr(text, i + 1, 1) == "\\") {
        # An escaped character literal: the closing quote is the first one after the escaped character.
        close_at = index(substr(text, i + 3), quote)
        if (close_at == 0) { fail(NR, "a character literal that does not end on its line"); i = length_of_line + 1; continue }
        out = out "0"
        i += 3 + close_at
        continue
      }
      if (substr(text, i + 2, 1) == quote) { out = out "0"; i += 3; continue }
      # A literal of one character longer than a byte: the bytes outside ASCII, then the quote.
      if (match(substr(text, i + 1), /^[^\t -~]+/) && substr(text, i + 1 + RLENGTH, 1) == quote) {
        out = out "0"
        i += 2 + RLENGTH
        continue
      }
      # A lifetime or a loop label: no state changes.
      out = out quote
      i++
      continue
    }
    out = out c
    i++
  }
  code = code out "\n"
}

END {
  if (state != "code") fail(NR, "a " state " that never ends: the file cannot be read as code")

  at = 0
  rest = code
  while ((found = index(rest, "sqlx")) > 0) {
    at += found
    before = at > 1 ? substr(code, at - 1, 1) : ""
    tail = substr(code, at + 4)
    rest = tail
    here = at
    at += 3
    # Part of a longer identifier (`tower_sessions_sqlx_store`): another crate, not this one.
    if (before ~ /[A-Za-z0-9_]/ || tail ~ /^[A-Za-z0-9_]/) continue
    line = line_of(here)
    if (tail !~ /^::/) {
      fail(line, "`sqlx` must be followed directly by `::` (no `use sqlx`, no rename, no macro argument)")
      continue
    }
    tail = substr(tail, 3)
    if (!match(tail, /^[A-Za-z0-9_]+(::[A-Za-z0-9_]+)*!?/)) {
      fail(line, "`sqlx::` must be followed by a query function or a listed path (no braces, no `*`, no `$`)")
      continue
    }
    path = substr(tail, 1, RLENGTH)
    tail = substr(tail, RLENGTH + 1)
    if (path in query_function) {
      if (tail ~ /^::</) {
        # Step over `::<...>`, counting brackets.
        open = 0
        for (j = 3; j <= length(tail); j++) {
          c = substr(tail, j, 1)
          if (c == "<") open++
          if (c == ">" && --open == 0) break
        }
        tail = substr(tail, j + 1)
      }
      if (tail !~ /^[ \t\n]*\([ \t\n]*"[ \t\n]*[,)]/)
        fail(line, "the SQL of `sqlx::" path "` must be one string literal, written at the call; values go in with `.bind()`")
      continue
    }
    ok = 0
    for (a in allowed) if (path == allowed[a] || index(path, allowed[a] "::") == 1) ok = 1
    if (!ok) fail(line, "`sqlx::" path "` is not on the list in scripts/sql-lint.awk")
  }

  at = 0
  rest = code
  while (match(rest, /begin_with|copy_in_raw|copy_out_raw/)) {
    at += RSTART + RLENGTH - 1
    fail(line_of(at), "`" substr(rest, RSTART, RLENGTH) "` takes SQL text that is not checked")
    rest = substr(rest, RSTART + RLENGTH)
  }

  at = 0
  rest = code
  while (match(rest, /(^|[^A-Za-z0-9_])include([^A-Za-z0-9_]|$)/)) {
    at += RSTART + RLENGTH - 1
    fail(line_of(at), "`include` (the macro, under any name) brings in code this lint does not read")
    rest = substr(rest, RSTART + RLENGTH)
  }

  # Every attribute, read to its closing bracket (an attribute may hold brackets of its own).
  at = 0
  rest = code
  while ((found = index(rest, "#")) > 0) {
    at += found
    rest = substr(rest, found + 1)
    if (!match(rest, /^[ \t\n]*!?[ \t\n]*\[/)) continue
    open = 0
    for (j = RLENGTH; j <= length(rest); j++) {
      c = substr(rest, j, 1)
      if (c == "[") open++
      if (c == "]" && --open == 0) break
    }
    if (open != 0) fail(line_of(at), "an attribute that never ends")
    else if (substr(rest, 1, j) ~ /[^A-Za-z0-9_]path[ \t\n]*=/)
      fail(line_of(at), "`path =` in an attribute brings in code this lint does not read")
  }

  # A macro written here can put an attribute, or a call, together from parts no rule above sees whole.
  at = 0
  rest = code
  while (match(rest, /(^|[^A-Za-z0-9_])macro(_rules)?([^A-Za-z0-9_]|$)/)) {
    at += RSTART + RLENGTH - 1
    fail(line_of(at), "a macro is defined: this lint cannot read what a macro puts together from parts")
    rest = substr(rest, RSTART + RLENGTH)
  }

  exit bad
}

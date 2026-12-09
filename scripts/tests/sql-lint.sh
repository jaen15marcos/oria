#!/usr/bin/env bash
# Acceptance test for M0-08: scripts/sql-lint.sh passes only SQL that is a string literal at the call.
set -euo pipefail
cd "$(dirname "$0")/../.."

check="$PWD/scripts/sql-lint.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sql-lint.XXXXXX")
trap 'rm -r "$tmp"' EXIT
fail=0
cases=0
number=0

# workspace <dir> [<dependency line>] builds a one-crate workspace with no source file yet.
workspace() {
  mkdir -p "$tmp/$1/crates/one/src"
  printf '[workspace]\nresolver = "3"\nmembers = ["crates/*"]\n' > "$tmp/$1/Cargo.toml"
  printf '[package]\nname = "one"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n%s\n' "${2:-}" \
    > "$tmp/$1/crates/one/Cargo.toml"
}

# expect <pass|fail> <label> <dir> [<text the output must contain>]
expect() {
  local want=$1 label=$2 dir=$3 text=${4:-} out got=pass
  cases=$((cases + 1))
  out=$("$check" "$tmp/$dir" 2>&1) || got=fail
  if [ "$got" != "$want" ]; then
    echo "FAIL $label: expected $want, got $got"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  elif [ -n "$text" ] && ! printf '%s\n' "$out" | grep -qF -- "$text"; then
    echo "FAIL $label: output lacks '$text'"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  fi
}

# rust <pass|fail> <label> <text the output must contain>: the Rust file is standard input.
rust() {
  number=$((number + 1))
  workspace "r$number"
  cat > "$tmp/r$number/crates/one/src/lib.rs"
  expect "$1" "$2" "r$number" "$3"
}

literal="must be one string literal"

# --- SQL that is built, for every query function (acceptance test 1, first point)
for name in query query_as query_scalar; do
  rust fail "$name with format!" "crates/one/src/lib.rs:2: the SQL of \`sqlx::$name\` $literal" <<EOF
fn f(id: &str) {
    sqlx::$name(&format!("select * from users where id = '{id}'"));
}
EOF
  rust fail "$name with +" "$literal" <<EOF
fn f(id: &str) {
    sqlx::$name(&("select * from users where id = ".to_owned() + id));
}
EOF
  rust fail "$name with push_str" "lib.rs:4: the SQL of \`sqlx::$name\` $literal" <<EOF
fn f(id: &str) {
    let mut sql = String::from("select * from users where id = ");
    sql.push_str(id);
    sqlx::$name(sql.as_str());
}
EOF
  rust pass "$name with a literal" "ok sql-lint: 1 files" <<EOF
fn f(id: &str) {
    sqlx::$name("select * from users where id = \$1").bind(id);
}
EOF
done
for name in query_with query_as_with query_scalar_with; do
  rust fail "$name with format!" "the SQL of \`sqlx::$name\` $literal" <<EOF
fn f(id: &str, a: A) {
    sqlx::$name(&format!("select * from users where id = '{id}'"), a);
}
EOF
  rust fail "$name with +" "$literal" <<EOF
fn f(id: &str, a: A) {
    sqlx::$name(&("select * from users where id = ".to_owned() + id), a);
}
EOF
  rust fail "$name with push_str" "$literal" <<EOF
fn f(id: &str, a: A) {
    let mut sql = String::new();
    sql.push_str(id);
    sqlx::$name(&sql, a);
}
EOF
  rust pass "$name with a literal and arguments" "ok sql-lint" <<EOF
fn f(a: A) {
    sqlx::$name("select * from users where id = \$1", a);
}
EOF
done

rust fail "a constant" "$literal" <<'EOF'
const ALL: &str = "select * from users";
fn f() { sqlx::query(ALL); }
EOF
rust fail "a leaked string" "$literal" <<'EOF'
fn f(s: String) { sqlx::query(String::leak(s)); }
EOF
rust fail "concat!" "$literal" <<'EOF'
fn f() { sqlx::query(concat!("select ", "1")); }
EOF
rust fail "a byte string" "$literal" <<'EOF'
fn f() { sqlx::query(b"select 1"); }
EOF
rust fail "a literal followed by a method call" "$literal" <<'EOF'
fn f(s: &str) { sqlx::query("select ".to_owned().add(s).leak()); }
EOF
rust fail "a block as the argument" "$literal" <<'EOF'
fn f(s: &str) { sqlx::query({ "select 1" }); }
EOF
rust fail "a turbofish and a built string" "the SQL of \`sqlx::query_as\` $literal" <<'EOF'
fn f(s: &str) { sqlx::query_as::<_, (i64, Vec<String>)>(&format!("select {s}")); }
EOF
rust fail "no argument list" "$literal" <<'EOF'
fn f() { let q = sqlx::query; }
EOF

# --- every other way to sqlx is refused (rule 1)
rust fail "use of a query function" "lib.rs:1: the SQL of \`sqlx::query\` $literal" <<'EOF'
use sqlx::query;
EOF
rust fail "use with a rename" "$literal" <<'EOF'
use sqlx::query as q;
fn f(s: &str) { q(s); }
EOF
rust fail "use with braces" "must be followed by a query function or a listed path" <<'EOF'
use sqlx::{query, PgPool};
EOF
rust fail "use with a star" "must be followed by a query function or a listed path" <<'EOF'
use sqlx::*;
EOF
rust fail "use sqlx" "lib.rs:1: \`sqlx\` must be followed directly by \`::\`" <<'EOF'
use sqlx;
EOF
rust fail "sqlx renamed in the file" "must be followed directly by \`::\`" <<'EOF'
use sqlx as db;
fn f(s: &str) { db::query(s); }
EOF
rust fail "a space before the colons" "must be followed directly by \`::\`" <<'EOF'
fn f(s: &str) { sqlx ::query(s); }
EOF
rust fail "sqlx as a macro argument" "must be followed directly by \`::\`" <<'EOF'
macro_rules! q { ($c:ident, $s:expr) => { $c::query($s) } }
fn f(s: &str) { q!(sqlx, s); }
EOF
rust fail "a macro variable after sqlx" "must be followed by a query function or a listed path" <<'EOF'
macro_rules! q { ($f:ident, $s:expr) => { sqlx::$f($s) } }
EOF
for path in AssertSqlSafe QueryBuilder raw_sql Executor prelude SqlStr query_builder::QueryBuilder postgres migrate::Migrator Errors; do
  rust fail "sqlx::$path" "lib.rs:2: \`sqlx::$path\` is not on the list" <<EOF
fn f() {
    let _ = sqlx::$path;
}
EOF
done

# --- rules 2 and 3
rust fail "begin_with" "lib.rs:1: \`begin_with\` takes SQL text" <<'EOF'
async fn f(pool: &sqlx::PgPool, s: &'static str) { pool.begin_with(s).await; }
EOF
rust fail "try_begin_with" "\`begin_with\` takes SQL text" <<'EOF'
async fn f(pool: &sqlx::PgPool, s: &'static str) { pool.try_begin_with(s).await; }
EOF
for method in copy_in_raw copy_out_raw; do
  rust fail "$method" "lib.rs:1: \`$method\` takes SQL text" <<EOF
async fn f(c: &mut sqlx::PgConnection, s: &str) { c.$method(s).await; }
EOF
done
rust fail "include under another name" "lib.rs:1: \`include\` (the macro, under any name)" <<'EOF'
use std::include as bring;
bring!("queries.txt");
EOF
rust fail "include!" "lib.rs:2: \`include\` (the macro, under any name) brings in code" <<'EOF'
fn f() {
    include!("queries.txt");
}
EOF
rust fail "a path attribute" "lib.rs:1: \`path =\` in an attribute" <<'EOF'
#[path = "../../../outside.txt"]
mod queries;
EOF
rust fail "a path attribute behind cfg_attr" "\`path =\` in an attribute" <<'EOF'
#[cfg_attr(all(), path = "outside.txt")]
mod queries;
EOF
rust fail "a path attribute after an attribute with brackets of its own" "lib.rs:1: \`path =\` in an attribute" <<'EOF'
#[cfg_attr(all(), rustfmt::skip([]), path = "outside.txt")]
mod queries;
EOF
rust fail "a path attribute over several lines, as a raw identifier" "lib.rs:2: \`path =\` in an attribute" <<'EOF'
fn f() {}
#
  [r#path
     = "outside.txt"]
mod queries;
EOF
rust fail "an attribute that never ends" "lib.rs:1: an attribute that never ends" <<'EOF'
#[cfg_attr(all(), a([)
mod queries;
EOF
macro="a macro is defined"
rust fail "a path attribute whose file comes from a macro variable" "lib.rs:1: \`path =\` in an attribute" <<'EOF'
macro_rules! m { ($p:literal) => { #[path = $p] mod q; } }
m!("other.txt");
EOF
rust fail "an attribute whose name comes from a macro variable" "lib.rs:1: $macro" <<'EOF'
macro_rules! m { ($k:ident) => { #[$k = "other.txt"] mod q; } }
m!(path);
EOF
rust fail "an attribute made of macro variables, behind cfg_attr" "lib.rs:1: $macro" <<'EOF'
macro_rules! m { ($a:tt $b:tt $c:tt) => { #![cfg_attr(all(), $a $b $c)] } }
EOF
rust fail "an attribute whose brackets come from a macro variable" "lib.rs:1: $macro" <<'EOF'
macro_rules! m { ($g:tt) => { # $g mod q; } }
m!([path = "other.txt"]);
EOF
rust fail "an attribute whose # and name come from macro variables" "lib.rs:2: $macro" <<'EOF'
fn f() {}
macro_rules! m { ($h:tt, $k:ident) => { $h [$k = "other.txt"] mod q; } }
m!(#, path);
EOF
rust fail "macro_rules as a raw identifier" "lib.rs:1: $macro" <<'EOF'
r#macro_rules! m { ($h:tt) => { $h } }
EOF
rust fail "a macro by the keyword" "lib.rs:1: $macro" <<'EOF'
pub macro m($h:tt) { $h }
EOF
rust pass "path = outside an attribute, attributes without it, a macro only in a longer name" "ok sql-lint" <<'EOF'
#![forbid(unsafe_code)]
#[derive(Debug)]
#[cfg_attr(test, allow(dead_code), doc(alias("x[]")))]
struct S { r#type: [u8; 2] }
fn macro_rules_of(path: &str) { info!(path = path, "seen"); }
EOF
rust fail "a first line that Rust skips, with a quote in it" "lib.rs:1: a first line that starts with \`#!\`" <<'EOF'
#! x "
fn f(s: &str) { sqlx::query(s); } // "
EOF
rust pass "an inner attribute on the first line" "ok sql-lint" <<'EOF'
#![forbid(unsafe_code)]
fn f() { sqlx::query("select 1"); }
EOF
rust pass "include_str!, and the word path used otherwise" "ok sql-lint" <<'EOF'
fn f(path: &str) -> bool {
    let text = include_str!("notes.txt");
    let path = path.trim();
    let _ = [path]; let path = "y";
    path == "x" && text.is_empty()
}
EOF

# --- text that only looks like a comment or a string does not hide a built query
rust fail "after a comment with a quote in it" "lib.rs:2: the SQL of \`sqlx::query\` $literal" <<'EOF'
// it is "fine
fn f(s: &str) { sqlx::query(s); }
EOF
rust fail "after a block comment with a quote in it" "lib.rs:2: the SQL" <<'EOF'
/* a " in /* a nested */ comment */
fn f(s: &str) { sqlx::query(s); }
EOF
rust fail "after a quote character literal" "lib.rs:2: the SQL" <<'EOF'
fn g<'a>(c: char, _: &'a str) -> bool { c == '"' || c == '\'' || c == '\\' || c == '\u{22}' }
fn f(s: &str) { sqlx::query(s); }
EOF
rust fail "after a raw string with a quote in it" "lib.rs:2: the SQL" <<'EOF'
const A: &str = r#"a " and a "# ; const B: &str = r"\";
fn f(s: &str) { sqlx::query(s); }
EOF
rust fail "after a string with an escaped quote and an escaped backslash" "lib.rs:2: the SQL" <<'EOF'
const A: &str = "a \" b \\";
fn f(s: &str) { sqlx::query(s); }
EOF
rust fail "after a string that ends its line with a backslash" "lib.rs:3: the SQL" <<'EOF'
const A: &str = "a \
  b";
fn f(s: &str) { sqlx::query(s); }
EOF
rust fail "a literal with a line that starts like a comment, then a built string" "lib.rs:2: the SQL of \`sqlx::query_with\` $literal" <<'EOF'
fn f(x: &str, a: A) {
    sqlx::query_with("select
//".to_owned().add(x).leak(), g("
", a));
}
EOF
rust fail "a comment between the name and the built string" "$literal" <<'EOF'
fn f(s: &str) { sqlx::query(/* "select 1" */ s); }
EOF
rust fail "after a character literal longer than a byte, next to a quote character" "lib.rs:2: the SQL" <<'EOF'
const A: [char; 3] = ['é','"','€'];
fn f(s: &str) { sqlx::query(s); }
EOF
rust pass "character literals longer than a byte, and such a lifetime" "ok sql-lint" <<'EOF'
const A: [char; 4] = ['é','"','€','😀'];
fn f<'é>(s: &'é str) { sqlx::query("select '\"'"); }
EOF
number=$((number + 1))
workspace "r$number"
printf '// a \000 byte "\nfn f(s: &str) { sqlx::query(s); } // "\n' > "$tmp/r$number/crates/one/src/lib.rs"
expect fail "a NUL byte" "r$number" "crates/one/src/lib.rs: a NUL byte"
rust fail "a string that never ends" "a string that never ends" <<'EOF'
const A: &str = "select 1;
EOF
rust fail "a raw string that never ends" "a raw that never ends" <<'EOF'
const A: &str = r##"select 1"#;
EOF
rust fail "a comment that never ends" "a comment that never ends" <<'EOF'
/* /* */
fn f() {}
EOF

# --- what passes
rust pass "raw, many-line and commented literals, turbofish, listed paths" "ok sql-lint: 1 files" <<'EOF'
//! Uses sqlx::query and sqlx::AssertSqlSafe only in words: `use sqlx::*` is refused.
/* sqlx::raw_sql /* nested: sqlx */ sqlx::QueryBuilder */
use tower_sessions_sqlx_store::PostgresStore;

const NOTE: &str = "sqlx::query(&format!(..)) is refused; so is use sqlx;";

pub struct Db(sqlx::PgPool);

pub async fn f<'a>(pool: &'a sqlx::PgPool, id: i64) -> Result<(), sqlx::Error> {
    let mut tx: sqlx::Transaction<'_, sqlx::Postgres> = pool.begin().await?;
    sqlx::query(r#"select "key" from feature_flags where id = $1"#).bind(id);
    sqlx::query(r"select 1");
    sqlx::query_as::<_, (i64, Vec<Option<String>>)>(
        // The SQL starts on its own line.
        "select id, tags -- a comment in SQL
           from t /* and another */
          where note <> '\"' and id = $1",
    )
    .bind(id);
    sqlx::query_scalar::<_, i64>( "select 1" , );
    sqlx::query_with("select $1", args);
    let _ = sqlx::postgres::PgPoolOptions::new();
    let _ = sqlx::Error::RowNotFound;
    sqlx::migrate!("./migrations");
    let _sqlx_note = my_sqlx();
    tx.commit().await
}
EOF
rust pass "no sqlx at all" "ok sql-lint: 1 files" <<'EOF'
pub fn f(uri: &Uri) -> Option<&str> { uri.query() }
EOF

# --- the workspace rules
workspace renamed 'db = { package = "sqlx", version = "=0.9.1" }'
printf 'fn f(s: &str) { db::query(s); }\n' > "$tmp/renamed/crates/one/src/lib.rs"
expect fail "sqlx renamed in Cargo.toml" renamed "one renames sqlx to db"

workspace named 'sqlx = "=0.9.1"'
printf 'fn f() { sqlx::query("select 1"); }\n' > "$tmp/named/crates/one/src/lib.rs"
expect pass "sqlx under its own name" named "ok sql-lint: 1 files"

workspace vendored 'foo = { path = "../../vendor/foo" }'
printf 'exclude = ["vendor/foo"]\n' >> "$tmp/vendored/Cargo.toml"
printf 'fn f() {}\n' > "$tmp/vendored/crates/one/src/lib.rs"
mkdir -p "$tmp/vendored/vendor/foo/src"
printf '[package]\nname = "foo"\nversion = "0.1.0"\nedition = "2024"\n' > "$tmp/vendored/vendor/foo/Cargo.toml"
printf 'pub fn f(s: &str) { sqlx::query(s); }\n' > "$tmp/vendored/vendor/foo/src/lib.rs"
expect fail "a path dependency outside the workspace members" vendored "one depends on foo by a path that is not a workspace member"

workspace member-dep 'two = { path = "../two" }'
printf 'fn f() {}\n' > "$tmp/member-dep/crates/one/src/lib.rs"
mkdir -p "$tmp/member-dep/crates/two/src"
printf '[package]\nname = "two"\nversion = "0.1.0"\nedition = "2024"\n' > "$tmp/member-dep/crates/two/Cargo.toml"
printf 'pub fn f() { sqlx::query("select 1"); }\n' > "$tmp/member-dep/crates/two/src/lib.rs"
expect pass "a path dependency on a workspace member" member-dep "ok sql-lint: 2 files"

workspace patched
printf 'fn f() {}\n' > "$tmp/patched/crates/one/src/lib.rs"
printf '\n[patch.crates-io]\nsqlx = { path = "vendor/sqlx" }\n' >> "$tmp/patched/Cargo.toml"
mkdir -p "$tmp/patched/vendor/sqlx/src"
printf '[package]\nname = "sqlx"\nversion = "0.9.1"\nedition = "2024"\n' > "$tmp/patched/vendor/sqlx/Cargo.toml"
: > "$tmp/patched/vendor/sqlx/src/lib.rs"
expect fail "a patched dependency" patched "Cargo.toml:5: the root manifest holds only [workspace] tables"

# The same patch in TOML's other spellings, and a replacement.
workspace dotted
printf 'fn f() {}\n' > "$tmp/dotted/crates/one/src/lib.rs"
printf 'patch.crates-io.sqlx = { path = "vendor/sqlx" }\n[workspace]\nmembers = ["crates/*"]\nresolver = "3"\n' > "$tmp/dotted/Cargo.toml"
expect fail "a patch as a dotted key before the first table" dotted "Cargo.toml:1: the root manifest holds only [workspace] tables"

spelt=0
for spelling in '[ patch . crates-io ]' '["patch".crates-io]' '["patch".crates-io]' '  [replace]'; do
  spelt=$((spelt + 1))
  workspace "spelt$spelt"
  printf 'fn f() {}\n' > "$tmp/spelt$spelt/crates/one/src/lib.rs"
  printf '%s\n' "$spelling" >> "$tmp/spelt$spelt/Cargo.toml"
  expect fail "a patch or replacement, spelling $spelt" "spelt$spelt" "Cargo.toml:4: the root manifest holds only [workspace] tables"
done

workspace tables
printf 'fn f() {}\n' > "$tmp/tables/crates/one/src/lib.rs"
printf '# The workspace.\n\n[workspace] # one\nresolver = "3"\nmembers = ["crates/*"]\n\n[workspace.lints.rust]\nunsafe_code = "forbid"\n' > "$tmp/tables/Cargo.toml"
expect pass "a root manifest of workspace tables and comments" tables "ok sql-lint: 1 files"

for name in config config.toml; do
  workspace "cargo-$name"
  printf 'fn f() {}\n' > "$tmp/cargo-$name/crates/one/src/lib.rs"
  mkdir "$tmp/cargo-$name/.cargo"
  printf '[net]\noffline = true\n' > "$tmp/cargo-$name/.cargo/$name"
  expect fail "a cargo configuration file, .cargo/$name" "cargo-$name" ".cargo/$name: a cargo configuration file in the repository"
done

# The outside path is the start of a member's path: only the whole path makes it a member.
workspace near 'cr = { path = "../../cr" }'
printf 'exclude = ["cr"]\n' >> "$tmp/near/Cargo.toml"
printf 'fn f() {}\n' > "$tmp/near/crates/one/src/lib.rs"
mkdir -p "$tmp/near/cr/src"
printf '[package]\nname = "cr"\nversion = "0.1.0"\nedition = "2024"\n' > "$tmp/near/cr/Cargo.toml"
printf 'pub fn f(s: &str) { sqlx::query(s); }\n' > "$tmp/near/cr/src/lib.rs"
expect fail "a path dependency whose path is the start of a member's" near "one depends on cr by a path that is not a workspace member"

workspace writer
printf 'fn f() {}\n' > "$tmp/writer/crates/one/src/lib.rs"
mkdir -p "$tmp/writer/crates/pm/src"
printf '[package]\nname = "pm"\nversion = "0.1.0"\nedition = "2024"\n\n[lib]\nproc-macro = true\n' > "$tmp/writer/crates/pm/Cargo.toml"
cat > "$tmp/writer/crates/pm/src/lib.rs" <<'EOF'
#[proc_macro]
pub fn q(i: proc_macro::TokenStream) -> proc_macro::TokenStream {
    format!("::sq{}::query(&format!(\"select {{}}\", {}))", "lx", i).parse().unwrap()
}
EOF
expect fail "a procedural macro crate in the workspace" writer "pm: the target pm is a procedural macro or a build script"

workspace built
printf 'fn f() {}\n' > "$tmp/built/crates/one/src/lib.rs"
printf 'fn main() {}\n' > "$tmp/built/crates/one/build.rs"
expect fail "a build script" built "one: the target build-script-build is a procedural macro or a build script"

workspace linked
printf 'fn f() {}\n' > "$tmp/linked/crates/one/src/lib.rs"
printf 'fn f(s: &str) { sqlx::query(s); }\n' > "$tmp/linked/outside.rs"
ln -s ../../../outside.rs "$tmp/linked/crates/one/src/more.rs"
expect fail "a symbolic link under crates" linked "a symbolic link under crates/"

workspace text
printf '\n[lib]\npath = "src/lib.txt"\n' >> "$tmp/text/crates/one/Cargo.toml"
printf 'fn f(s: &str) { sqlx::query(s); }\n' > "$tmp/text/crates/one/src/lib.txt"
printf 'fn f() {}\n' > "$tmp/text/crates/one/src/other.rs"
expect fail "a target that is not a .rs file" text "one: the target one is not a .rs file under crates/"

workspace upper
printf 'mod more;\n' > "$tmp/upper/crates/one/src/lib.rs"
printf 'fn f(s: &str) { sqlx::query(s); }\n' > "$tmp/upper/crates/one/src/more.RS"
expect fail "a file name in capitals is read" upper "the SQL"

workspace empty
printf '\n[lib]\npath = "../../lib.rs"\n' >> "$tmp/empty/crates/one/Cargo.toml"
printf 'fn f() {}\n' > "$tmp/empty/lib.rs"
expect fail "a target outside crates" empty "one: the target one is not a .rs file under crates/"
expect fail "no Rust file" empty "no .rs file under"

workspace names
printf 'fn f() {}\n' > "$tmp/names/crates/one/src/lib.rs"
printf 'fn f() { sqlx::query("select 1"); }\n' > "$tmp/names/crates/one/src/a b.rs"
printf 'fn f(s: &str) { sqlx::query(s); }\n' > "$tmp/names/crates/one/src/code=1.rs"
expect fail "file names with a space and an equals sign are read" names "crates/one/src/code=1.rs:1: the SQL"
rm "$tmp/names/crates/one/src/code=1.rs"
printf 'fn f() { sqlx::query("select 2"); }\n' > "$tmp/names/crates/one/src/code=1.rs"
expect pass "file names with a space and an equals sign pass" names "ok sql-lint: 3 files"

workspace two
printf 'fn f() {}\n' > "$tmp/two/crates/one/src/lib.rs"
mkdir -p "$tmp/two/crates/one/tests/deep"
printf 'fn a(s: &str) { sqlx::query(s); }\nuse sqlx::*;\n' > "$tmp/two/crates/one/tests/deep/t.rs"
expect fail "every finding of a file in a deeper directory is reported" two "crates/one/tests/deep/t.rs:2: \`sqlx::\` must be followed"

# --- this workspace
cases=$((cases + 1))
if ! out=$("$check" 2>&1) || ! printf '%s\n' "$out" | grep -Eq '^ok sql-lint: [1-9][0-9]* files'; then
  echo "FAIL the workspace does not pass scripts/sql-lint.sh"
  printf '%s\n' "$out" | sed 's/^/  /'
  fail=1
fi

[ "$fail" -eq 0 ] && echo "ok sql-lint test: $cases cases"
exit "$fail"

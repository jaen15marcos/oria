//! Adding companies (objective 14): `app companies add "Name" [website]` and
//! `app companies import names.txt` find each company's boards on every source
//! (`jobs::discover`) and store the company and the boards found. The worker reads them from
//! its next turn. A name with no board is reported and not stored.

use jobs::discover::{Found, discover};
use jobs::{Reader, Source};
use uuid::Uuid;

use crate::config::Config;
use crate::db;

/// The slug of a company name: lowercase letters, digits and hyphens.
pub fn slug(name: &str) -> String {
    let folded = profile::taxonomy::fold(name);
    let mut out = String::new();
    for c in folded.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

/// Finds and stores the boards of one company; answers what was found. A `known` board
/// (`smartrecruiters/Ubisoft2`) is read instead of guessing: some sources use tokens no name
/// gives.
pub async fn add(
    pool: &sqlx::PgPool,
    reader: &Reader,
    name: &str,
    website: Option<&str>,
    known: Option<(Source, &str)>,
) -> Result<Vec<Found>, sqlx::Error> {
    let name = name.trim();
    let slug = slug(name);
    if slug.is_empty() {
        return Ok(Vec::new());
    }
    let found = match known {
        Some((source, board)) => match reader.read(source, board, None, None).await {
            Ok(jobs::Fetched::Postings {
                postings, total, ..
            }) if total > 0 => {
                vec![Found {
                    source,
                    board: board.to_owned(),
                    total,
                    canadian: postings.len(),
                }]
            }
            _ => Vec::new(),
        },
        None => discover(reader, name, &Source::BOARDS).await,
    };
    if found.is_empty() {
        return Ok(found);
    }
    let mut transaction = db::as_system(pool).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO companies (name, slug, website) VALUES ($1, $2, $3)
         ON CONFLICT (slug) DO UPDATE SET website = coalesce($3, companies.website) RETURNING id",
    )
    .bind(name)
    .bind(&slug)
    .bind(website)
    .fetch_one(&mut *transaction)
    .await?;
    for board in &found {
        sqlx::query(
            "INSERT INTO job_boards (source, board, employer, company_id) VALUES ($1, $2, $3, $4)
             ON CONFLICT (source, board) DO UPDATE SET company_id = $4, active = true, next_read_at = NULL, failures = 0",
        )
        .bind(board.source.as_str())
        .bind(&board.board)
        .bind(name)
        .bind(id)
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(found)
}

fn line(name: &str, found: &[Found]) -> String {
    if found.is_empty() {
        return format!("{name}: no board found");
    }
    let boards: Vec<String> = found
        .iter()
        .map(|f| {
            format!(
                "{}/{} ({} postings, {} in Canada)",
                f.source.as_str(),
                f.board,
                f.total,
                f.canadian
            )
        })
        .collect();
    format!("{name}: {}", boards.join(", "))
}

const USAGE: &str = "usage: app companies add \"Name\" [website] [--board=source/token] | app companies import <file> | app companies verify <slug> <email> | app companies refuse <slug> <email>";

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Add {
        name: String,
        website: Option<String>,
        /// A board given by hand (`--board=smartrecruiters/Ubisoft2`), read instead of guessed.
        known: Option<(Source, String)>,
    },
    /// A file with one company name a line; blank lines and `#` lines are skipped.
    Import { path: String },
    /// The operator's answer to a person's claim to act for a company as an employer.
    Decide {
        slug: String,
        email: String,
        verified: bool,
    },
}

fn parse(args: &[String]) -> Result<Command, String> {
    let mut known = None;
    let mut plain: Vec<&str> = Vec::new();
    for arg in args {
        match arg.strip_prefix("--board=") {
            Some(board) => {
                let parsed = board
                    .split_once('/')
                    .and_then(|(source, token)| Some((Source::parse(source)?, token)))
                    .filter(|(source, token)| Source::BOARDS.contains(source) && !token.is_empty());
                let Some((source, token)) = parsed else {
                    return Err(format!(
                        "'{arg}' is not --board=source/token with a source oria reads"
                    ));
                };
                known = Some((source, token.to_owned()));
            }
            None => plain.push(arg),
        }
    }
    match plain.as_slice() {
        ["add", name] => Ok(Command::Add {
            name: (*name).to_owned(),
            website: None,
            known,
        }),
        ["add", name, website] => Ok(Command::Add {
            name: (*name).to_owned(),
            website: Some((*website).to_owned()),
            known,
        }),
        [answer @ ("verify" | "refuse"), slug, email] if known.is_none() => Ok(Command::Decide {
            slug: (*slug).to_owned(),
            email: (*email).to_owned(),
            verified: *answer == "verify",
        }),
        // A board belongs to one company: not to every name of a file.
        ["import", path] if known.is_none() => Ok(Command::Import {
            path: (*path).to_owned(),
        }),
        _ => Err(USAGE.to_owned()),
    }
}

/// `app companies add "Name" [website] [--board=source/token]` or
/// `app companies import <file with one name a line>`. Prints what was found for each name.
pub async fn cli(args: &[String]) -> Result<(), String> {
    let command = parse(args)?;
    let url = Config::database_url_from_env().map_err(|error| error.to_string())?;
    let pool = db::pool(&url)?;
    let reader = Reader::default();
    match command {
        Command::Add {
            name,
            website,
            known,
        } => {
            let board = known
                .as_ref()
                .map(|(source, board)| (*source, board.as_str()));
            add_and_say(&pool, &reader, &name, website.as_deref(), board).await
        }
        Command::Decide {
            slug,
            email,
            verified,
        } => {
            let found = crate::employers::decide(&pool, &slug, &email, verified)
                .await
                .map_err(|error| format!("the database refused: {error}"))?;
            if !found {
                return Err(format!(
                    "nobody with that address has asked to act for '{slug}'"
                ));
            }
            println!(
                "{slug}: {email} {}",
                if verified {
                    "may now publish roles"
                } else {
                    "was refused"
                }
            );
            Ok(())
        }
        Command::Import { path } => {
            let names = std::fs::read_to_string(&path)
                .map_err(|error| format!("cannot read {path}: {error}"))?;
            let names = names
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'));
            for name in names {
                add_and_say(&pool, &reader, name, None, None).await?;
            }
            Ok(())
        }
    }
}

/// Adds one company and prints what was found for it.
async fn add_and_say(
    pool: &sqlx::PgPool,
    reader: &Reader,
    name: &str,
    website: Option<&str>,
    known: Option<(Source, &str)>,
) -> Result<(), String> {
    let found = add(pool, reader, name, website, known)
        .await
        .map_err(|error| format!("the database refused: {error}"))?;
    println!("{}", line(name, &found));
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::routing::get;
    use serde_json::json;

    use super::*;
    use crate::db::tests::TestDb;

    #[test]
    fn the_command_line_is_read_strictly() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            parse(&args(&[
                "add",
                "Ubisoft",
                "ubisoft.com",
                "--board=smartrecruiters/Ubisoft2"
            ])),
            Ok(Command::Add {
                name: "Ubisoft".into(),
                website: Some("ubisoft.com".into()),
                known: Some((Source::SmartRecruiters, "Ubisoft2".into())),
            })
        );
        assert_eq!(
            parse(&args(&["add", "KOHO"])),
            Ok(Command::Add {
                name: "KOHO".into(),
                website: None,
                known: None
            })
        );
        assert_eq!(
            parse(&args(&["verify", "acme", "ada@acme.example"])),
            Ok(Command::Decide {
                slug: "acme".into(),
                email: "ada@acme.example".into(),
                verified: true
            })
        );
        assert_eq!(
            parse(&args(&["refuse", "acme", "ada@acme.example"])),
            Ok(Command::Decide {
                slug: "acme".into(),
                email: "ada@acme.example".into(),
                verified: false
            })
        );
        assert!(parse(&args(&["verify", "acme"])).is_err());
        assert_eq!(
            parse(&args(&["import", "names.txt"])),
            Ok(Command::Import {
                path: "names.txt".into()
            })
        );
        // A board with a file of names, a source that is not read by board, a missing token,
        // an unknown word, too many words: each is refused with words that say why.
        assert_eq!(
            parse(&args(&["import", "names.txt", "--board=lever/x"])),
            Err(USAGE.to_owned())
        );
        for bad in [
            "--board=adzuna/ca",
            "--board=workday/x",
            "--board=lever/",
            "--board=lever",
        ] {
            assert!(
                parse(&args(&["add", "X", bad])).unwrap_err().contains(bad),
                "{bad}"
            );
        }
        assert_eq!(parse(&args(&["remove", "X"])), Err(USAGE.to_owned()));
        assert_eq!(
            parse(&args(&["add", "X", "x.com", "extra"])),
            Err(USAGE.to_owned())
        );
        assert_eq!(parse(&[]), Err(USAGE.to_owned()));
    }

    #[test]
    fn slugs_and_lines_read_well() {
        assert_eq!(slug("Neo Financial"), "neo-financial");
        assert_eq!(slug("  Ça Va Inc. "), "ca-va-inc");
        assert_eq!(slug("&&"), "");
        let found = [Found {
            source: Source::Ashby,
            board: "koho".into(),
            total: 9,
            canadian: 9,
        }];
        assert_eq!(
            line("KOHO", &found),
            "KOHO: ashby/koho (9 postings, 9 in Canada)"
        );
        assert_eq!(line("Nobody", &[]), "Nobody: no board found");
    }

    #[tokio::test]
    async fn a_company_is_stored_with_the_boards_found_and_read_next() {
        let db = TestDb::migrated().await;
        let jobs = json!({"jobs": [{"id": "a", "title": "Accountant", "location": "Calgary, AB", "jobUrl": "https://x", "isListed": true}]});
        let app = axum::Router::new().route(
            "/posting-api/job-board/neofinancial",
            get(move || {
                let jobs = jobs.clone();
                async move { axum::Json(jobs) }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let reader = Reader::new(jobs::reader::Bases::all(&base), Duration::ZERO);

        let found = add(
            &db.pool,
            &reader,
            " Neo Financial ",
            Some("neofinancial.com"),
            None,
        )
        .await
        .unwrap();
        assert_eq!(found.len(), 1);
        assert!(
            add(&db.pool, &reader, "Nobody At All", None, None)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            add(&db.pool, &reader, "!!", None, None)
                .await
                .unwrap()
                .is_empty()
        );
        let (slug, website, labelled): (String, Option<String>, String) =
            sqlx::query_as("SELECT slug, website, labelled_by FROM companies")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(
            (slug.as_str(), website.as_deref(), labelled.as_str()),
            ("neo-financial", Some("neofinancial.com"), "none")
        );
        let outcome = crate::jobs_index::refresh(&db.pool, &reader).await.unwrap();
        assert_eq!((outcome.boards, outcome.postings), (1, 1));
        // A known board is read as given; one that does not answer is not stored.
        let known = add(
            &db.pool,
            &reader,
            "Neo",
            None,
            Some((Source::Ashby, "neofinancial")),
        )
        .await
        .unwrap();
        assert_eq!(known[0].board, "neofinancial");
        assert!(
            add(
                &db.pool,
                &reader,
                "Gone",
                None,
                Some((Source::Lever, "gone"))
            )
            .await
            .unwrap()
            .is_empty()
        );
        db.drop_schema().await;
    }
}

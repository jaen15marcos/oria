//! Adding companies (objective 14): `app companies add "Name" [website]` and
//! `app companies import names.txt` find each company's boards on every source
//! (`jobs::discover`) and store the company and the boards found. The worker reads them from
//! its next turn. A name with no board is reported and not stored.

use jobs::discover::{Found, discover};
use jobs::{Reader, Source};
use uuid::Uuid;

use crate::config::Config;
use crate::db;

pub const SOURCES: [Source; 6] = Source::ALL;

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
        None => discover(reader, name, &SOURCES).await,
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

/// `app companies add "Name" [website]` or `app companies import <file with one name a line>`.
pub async fn cli(args: &[String]) -> Result<(), String> {
    let url = Config::database_url_from_env().map_err(|error| error.to_string())?;
    let pool = db::pool(&url)?;
    let reader = Reader::default();
    let known: Option<(Source, String)> = args.iter().find_map(|arg| {
        let (source, board) = arg.strip_prefix("--board=")?.split_once('/')?;
        Some((Source::parse(source)?, board.to_owned()))
    });
    let args: Vec<String> = args
        .iter()
        .filter(|arg| !arg.starts_with("--board="))
        .cloned()
        .collect();
    let names: Vec<(String, Option<String>)> = match args.as_slice() {
        [command, name, rest @ ..] if command == "add" => {
            vec![(name.clone(), rest.first().cloned())]
        }
        [command, path] if command == "import" => std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {path}: {error}"))?
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|name| (name.to_owned(), None))
            .collect(),
        _ => {
            return Err(
                "usage: app companies add \"Name\" [website] [--board=source/token] | app companies import <file>"
                    .into(),
            );
        }
    };
    for (name, website) in names {
        let board = known
            .as_ref()
            .map(|(source, board)| (*source, board.as_str()));
        let found = add(&pool, &reader, &name, website.as_deref(), board)
            .await
            .map_err(|error| format!("the database refused: {error}"))?;
        println!("{}", line(&name, &found));
    }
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

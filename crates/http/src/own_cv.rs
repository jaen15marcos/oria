//! A person's own CV as a document: one CV, eight formats (the owner's request of
//! 2026-12-11; it settles D-15 of `docs/OPEN_DECISIONS.md`).
//!
//! `GET /api/v1/cv` answers the content, the details that head the page and the format the
//! person chose; `PUT /api/v1/cv` changes any of the three. The content is the evidence read
//! off the CV they added, word for word, until they edit it: no model writes anything here,
//! so nothing can be invented. The eight formats are drawn by the browser from this one
//! answer, and the PDF is the browser's own print of the chosen one.
//!
//! An edit changes this document only. The evidence that a tailored CV is checked against
//! (`apply::validator`) stays what the CV said.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use profile::cv::Evidence;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;

/// The formats, in the order they are offered. The same list is in the check of migration
/// 0023 and in `web/src/cv/formats.ts`.
pub const FORMATS: [&str; 8] = [
    "classic",
    "modern",
    "minimal",
    "executive",
    "editorial",
    "technical",
    "sidebar",
    "plain",
];

/// What heads the page. The evidence holds none of it: the person types it once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Contact {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub location: String,
    pub link: String,
}

/// The longest any one line of a CV may be, and the most entries of each kind: a real CV is
/// far inside these, and a script cannot store a book.
const LINE: usize = 600;
const SUMMARY: usize = 2_000;
const ENTRIES: usize = 40;
const LINES: usize = 30;
const SKILLS: usize = 80;

fn refused(code: &'static str, message: &'static str) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, code, message)
}

fn fits(text: &str, most: usize) -> bool {
    text.chars().count() <= most
}

fn contact_fits(contact: &Contact) -> bool {
    [
        (&contact.name, 120),
        (&contact.email, 254),
        (&contact.phone, 40),
        (&contact.location, 120),
        (&contact.link, 200),
    ]
    .into_iter()
    .all(|(text, most)| fits(text, most))
}

fn content_fits(content: &Evidence) -> bool {
    let line = |text: &String| fits(text, LINE);
    let optional = |text: &Option<String>| text.as_ref().is_none_or(line);
    content
        .summary
        .as_ref()
        .is_none_or(|text| fits(text, SUMMARY))
        && content.experience.len() <= ENTRIES
        && content.education.len() <= ENTRIES
        && content.projects.len() <= ENTRIES
        && content.skills.len() <= SKILLS
        && content.skills.iter().all(line)
        && content.experience.iter().all(|job| {
            line(&job.employer)
                && line(&job.title)
                && optional(&job.start)
                && optional(&job.end)
                && job.lines.len() <= LINES
                && job.lines.iter().all(line)
        })
        && content.education.iter().all(|school| {
            line(&school.institution) && optional(&school.credential) && optional(&school.year)
        })
        && content.projects.iter().all(|project| {
            line(&project.name) && project.lines.len() <= LINES && project.lines.iter().all(line)
        })
}

/// The person's CV as it stands, or `None` when there is nothing to show yet: no CV of
/// theirs has been read and they have written no content of their own.
async fn current(
    transaction: &mut Transaction<'static, Postgres>,
    user: &CurrentUser,
) -> Result<Option<Value>, sqlx::Error> {
    let read: Option<Value> = sqlx::query_scalar(
        "SELECT evidence FROM documents WHERE user_id = $1 AND status = 'done'
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(user.id)
    .fetch_optional(&mut **transaction)
    .await?;
    let kept: Option<(String, Value, Option<Value>)> =
        sqlx::query_as("SELECT format, contact, content FROM cvs WHERE user_id = $1")
            .bind(user.id)
            .fetch_optional(&mut **transaction)
            .await?;
    let (format, contact, edited) =
        kept.unwrap_or_else(|| (FORMATS[0].to_owned(), json!({}), None));
    let Some(content) = edited.clone().or(read) else {
        return Ok(None);
    };
    let mut contact: Contact = serde_json::from_value(contact).unwrap_or_default();
    // The address they signed up with, until they give another for their CV.
    if contact.email.is_empty() {
        contact.email.clone_from(&user.email);
    }
    Ok(Some(json!({
        "cv": { "format": format, "contact": contact, "content": content, "edited": edited.is_some() },
        "formats": FORMATS,
    })))
}

/// Why there is nothing to show: no CV yet (`cv_needed`), or one that was added and has not
/// been read yet (`cv_waiting`), which is not the person's to fix.
async fn nothing_yet(
    transaction: &mut Transaction<'static, Postgres>,
    user: &CurrentUser,
) -> ApiError {
    let waiting: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM documents WHERE user_id = $1
                        AND status IN ('received', 'reading', 'understanding', 'queued'))",
    )
    .bind(user.id)
    .fetch_one(&mut **transaction)
    .await
    .unwrap_or(false);
    if waiting {
        ApiError::new(
            StatusCode::CONFLICT,
            "cv_waiting",
            "Your CV is waiting to be read. Its formats appear here as soon as it has been.",
        )
    } else {
        ApiError::new(
            StatusCode::CONFLICT,
            "cv_needed",
            "Add your CV first: every format is made from what it says.",
        )
    }
}

/// `GET /api/v1/cv`: the content, the contact details and the chosen format; 409 `cv_needed`
/// before a CV has been read.
pub async fn show(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let Some(body) = current(&mut transaction, &user).await.map_err(database)? else {
        return Err(nothing_yet(&mut transaction, &user).await);
    };
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

/// `PUT /api/v1/cv` with any of `format`, `contact` and `content`: keeps what was sent and
/// answers the CV as it now stands. `content: null` goes back to the CV as it was read.
pub async fn save(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let Some(body) = body.as_object() else {
        return Err(refused(
            "invalid_cv",
            "Send the format, the contact details or the content.",
        ));
    };
    let format = match body.get("format") {
        None => None,
        Some(value) => Some(
            value
                .as_str()
                .filter(|format| FORMATS.contains(format))
                .ok_or_else(|| refused("unknown_format", "Choose one of the eight formats."))?,
        ),
    };
    let contact = match body.get("contact") {
        None => None,
        Some(value) => Some(
            serde_json::from_value::<Contact>(value.clone())
                .ok()
                .filter(contact_fits)
                .ok_or_else(|| {
                    refused(
                        "invalid_contact",
                        "One of your details is too long or not text.",
                    )
                })?,
        ),
    };
    // Outer None: not sent. Inner None: back to the CV as read.
    let content = match body.get("content") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(value) => Some(Some(
            serde_json::from_value::<Evidence>(value.clone())
                .ok()
                .filter(content_fits)
                .ok_or_else(|| {
                    refused(
                        "invalid_cv",
                        "The content is not a CV we can keep, or part of it is too long.",
                    )
                })?,
        )),
    };
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    sqlx::query("INSERT INTO cvs (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING")
        .bind(user.id)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    if let Some(format) = format {
        sqlx::query("UPDATE cvs SET format = $2 WHERE user_id = $1")
            .bind(user.id)
            .bind(format)
            .execute(&mut *transaction)
            .await
            .map_err(database)?;
    }
    if let Some(contact) = contact {
        sqlx::query("UPDATE cvs SET contact = $2 WHERE user_id = $1")
            .bind(user.id)
            .bind(json!(contact))
            .execute(&mut *transaction)
            .await
            .map_err(database)?;
    }
    if let Some(content) = content {
        sqlx::query("UPDATE cvs SET content = $2 WHERE user_id = $1")
            .bind(user.id)
            .bind(content.map(|content| json!(content)))
            .execute(&mut *transaction)
            .await
            .map_err(database)?;
    }
    // Nothing to set a format or details on yet: what was sent is not kept either.
    let Some(body) = current(&mut transaction, &user).await.map_err(database)? else {
        return Err(nothing_yet(&mut transaction, &user).await);
    };
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, header};

    use super::*;
    use crate::db::tests::TestDb;
    use crate::matching::tests::signed_up;
    use crate::test_support::{body_json, send};

    async fn call(
        state: &AppState,
        cookie: &str,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, cookie)
            .header(header::ORIGIN, "http://localhost")
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let app = crate::with_middleware(crate::routes(state.clone()));
        let response = send(app, request).await;
        (response.status().as_u16(), body_json(response).await)
    }

    fn evidence() -> Value {
        json!({
            "summary": "Analyst who builds revenue reporting.",
            "experience": [{
                "employer": "Shopify", "title": "Data Analyst", "start": "2022-03", "end": "present",
                "lines": ["Built weekly revenue dashboards in SQL and Python"]
            }],
            "education": [{ "institution": "University of Waterloo", "credential": "BMath", "year": "2020" }],
            "skills": ["SQL", "Python"],
            "projects": []
        })
    }

    #[tokio::test]
    async fn a_cv_is_the_evidence_word_for_word_until_the_person_edits_it() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        let put = |body: Value| call(&state, &cookie, "PUT", "/api/v1/cv", Some(body));

        // Nothing to set before a CV has been read, whatever is chosen.
        let (status, none) = call(&state, &cookie, "GET", "/api/v1/cv", None).await;
        assert_eq!(
            (status, none["error"]["code"].as_str()),
            (409, Some("cv_needed"))
        );
        assert_eq!(put(json!({ "format": "modern" })).await.0, 409);
        // A CV added and not read yet: said as waiting, which is not the person's to fix.
        sqlx::query(
            "INSERT INTO documents (user_id, kind, source, size_bytes, sha256, text, status)
             VALUES ($1, 'cv', 'pasted', 1, sha256('x'), 'x', 'queued')",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        let (status, waiting) = call(&state, &cookie, "GET", "/api/v1/cv", None).await;
        assert_eq!(
            (status, waiting["error"]["code"].as_str()),
            (409, Some("cv_waiting"))
        );
        let (status, waiting) = put(json!({ "format": "modern" })).await;
        assert_eq!(
            (status, waiting["error"]["code"].as_str()),
            (409, Some("cv_waiting"))
        );
        sqlx::query("UPDATE documents SET status = 'done', evidence = $2 WHERE user_id = $1")
            .bind(ada)
            .bind(evidence())
            .execute(&db.admin)
            .await
            .unwrap();

        // As read: the evidence itself, the first format, the account's address.
        let (status, read) = call(&state, &cookie, "GET", "/api/v1/cv", None).await;
        assert_eq!(status, 200, "{read}");
        assert_eq!(read["cv"]["content"], evidence());
        assert_eq!(read["cv"]["edited"], false);
        assert_eq!(read["cv"]["format"], "classic");
        assert_eq!(read["cv"]["contact"]["email"], "ada@example.ca");
        assert_eq!(read["cv"]["contact"]["name"], "");
        assert_eq!(read["formats"].as_array().map(Vec::len), Some(8));

        // The details that head the page, and another format: the content is untouched.
        let (status, kept) = put(json!({
            "format": "technical",
            "contact": { "name": "Ada Lovelace", "phone": "416 555 0100", "location": "Toronto, ON" }
        }))
        .await;
        assert_eq!(status, 200, "{kept}");
        assert_eq!(kept["cv"]["format"], "technical");
        assert_eq!(kept["cv"]["contact"]["name"], "Ada Lovelace");
        assert_eq!(kept["cv"]["contact"]["email"], "ada@example.ca");
        assert_eq!(kept["cv"]["content"], evidence());

        // An edit is kept as written, and only here: the evidence stays what the CV said.
        let mut mine = evidence();
        mine["experience"][0]["lines"][0] =
            json!("Built the weekly revenue dashboards the finance team runs on");
        mine["skills"] = json!(["SQL", "Python", "dbt"]);
        let (_, edited) = put(json!({ "content": mine })).await;
        assert_eq!(edited["cv"]["content"], mine);
        assert_eq!(edited["cv"]["edited"], true);
        assert_eq!(edited["cv"]["format"], "technical");
        let stored: Value = sqlx::query_scalar("SELECT evidence FROM documents WHERE user_id = $1")
            .bind(ada)
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(stored, evidence());

        // Refused, each with its reason, and nothing changes: a format that is not one of the
        // eight, a detail that is not text, a field a CV does not have, a line too long to be one.
        for (body, code) in [
            (json!({ "format": "comic" }), "unknown_format"),
            (json!({ "contact": { "name": 7 } }), "invalid_contact"),
            (json!({ "contact": { "age": "36" } }), "invalid_contact"),
            (
                json!({ "contact": { "name": "a".repeat(121) } }),
                "invalid_contact",
            ),
            (json!({ "content": { "awards": ["Best"] } }), "invalid_cv"),
            (
                json!({ "content": { "skills": ["s".repeat(601)] } }),
                "invalid_cv",
            ),
            (
                json!({ "content": { "skills": vec!["s"; 81] } }),
                "invalid_cv",
            ),
            (json!(["classic"]), "invalid_cv"),
        ] {
            let (status, refused) = put(body.clone()).await;
            assert_eq!(
                (status, refused["error"]["code"].as_str()),
                (422, Some(code)),
                "{body}"
            );
        }
        let (_, still) = call(&state, &cookie, "GET", "/api/v1/cv", None).await;
        assert_eq!(still, edited);

        // A zero byte cannot be kept in text or in JSON: said as the sender's mistake, not a fault.
        for body in [
            json!({ "contact": { "name": "Ada\u{0}Lovelace" } }),
            json!({ "content": { "skills": ["SQL\u{0}"] } }),
        ] {
            let (status, refused) = put(body.clone()).await;
            assert_eq!(
                (status, refused["error"]["code"].as_str()),
                (422, Some("invalid_text")),
                "{body}"
            );
        }

        // The download holds the person's edit, word for word.
        assert_ne!(edited["cv"]["content"], evidence());
        let (_, export) = call(&state, &cookie, "GET", "/api/v1/me/export", None).await;
        assert_eq!(export["cv"]["content"], edited["cv"]["content"]);

        // Back to the CV as it was read; the format and details stay.
        let (_, back) = put(json!({ "content": null })).await;
        assert_eq!(back["cv"]["content"], evidence());
        assert_eq!(back["cv"]["edited"], false);
        assert_eq!(back["cv"]["contact"]["name"], "Ada Lovelace");

        // Another person has none of it; the download holds it; deleting the account removes it.
        let (theirs, _) = signed_up(&state, "bob@example.ca").await;
        assert_eq!(
            call(&state, &theirs, "GET", "/api/v1/cv", None).await.0,
            409
        );
        let (_, export) = call(&state, &cookie, "GET", "/api/v1/me/export", None).await;
        assert_eq!(export["cv"]["format"], "technical");
        assert_eq!(export["cv"]["contact"]["name"], "Ada Lovelace");
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM cvs")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(left, 0);
        db.drop_schema().await;
    }
}

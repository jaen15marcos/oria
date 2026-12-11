//! CV intake (M1-05, spec 3.2 question 10 and 3.3): upload a PDF, Word, OpenDocument, RTF or
//! text file, or paste the text; the evidence profile is read in the background, and the screen follows its stages
//! (received, reading, understanding, done) by polling `GET /api/v1/profile/cv`. A CV that
//! cannot be read now (no model route, a ceiling reached) waits as `queued` for the worker.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use profile::cv::{self, Evidence, Kind, Refused, Source};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;
use crate::{AppState, extract};

/// The largest request body the upload route accepts.
pub const BODY_LIMIT: usize = cv::MAX_FILE_BYTES + 1;

fn refused(Refused(message): Refused) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "unreadable_cv", message)
}

/// CVs kept for one person: the newest, and two before it.
const KEPT: i64 = 3;

/// The name the browser sent in `X-Filename` (percent-encoded), reduced to a plain file
/// name: no path, no control characters, at most 255 characters.
fn filename(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("x-filename")?.to_str().ok()?;
    let mut bytes = Vec::with_capacity(raw.len());
    let mut input = raw.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let hex: Vec<u8> = input.by_ref().take(2).collect();
            let value = std::str::from_utf8(&hex)
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())?;
            bytes.push(value);
        } else {
            bytes.push(byte);
        }
    }
    let name = String::from_utf8(bytes).ok()?;
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name.chars().filter(|c| !c.is_control()).take(255).collect();
    Some(name.trim().to_owned()).filter(|name| !name.is_empty())
}

/// `PUT /api/v1/profile/cv`: the file is the body.
pub async fn upload(
    State(state): State<AppState>,
    user: CurrentUser,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if body.len() > cv::MAX_FILE_BYTES {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            "That file is larger than 10 MB. Upload a smaller one, or paste the text.",
        ));
    }
    let kind = cv::kind(&body).map_err(refused)?;
    let (source, text) = match kind {
        // Read to Markdown in a separate process when possible: a fraction of the tokens.
        Kind::Pdf => match &state.extractor {
            Some(program) => ("pdf", extract::pdf_text(program, &body).await),
            None => ("pdf", None),
        },
        // Word, OpenDocument, RTF and plain text are read here, to Markdown where they have
        // structure (objective 20).
        other => {
            let bytes = body.clone();
            let text = tokio::task::spawn_blocking(move || cv::file_text(other, &bytes))
                .await
                .map_err(|_| ApiError::from_status(StatusCode::INTERNAL_SERVER_ERROR))?
                .map_err(refused)?;
            (other.as_str(), Some(text))
        }
    };
    let name = filename(&headers);
    accept(
        &state,
        user.id,
        source,
        name,
        Some(body.to_vec()),
        text,
        body.len(),
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pasted {
    text: String,
}

/// `POST /api/v1/profile/cv/text`.
pub async fn paste(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(pasted): Json<Pasted>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let text = cv::pasted(&pasted.text).map_err(refused)?;
    let size = text.len();
    accept(&state, user.id, "pasted", None, None, Some(text), size).await
}

#[allow(clippy::too_many_arguments)]
async fn accept(
    state: &AppState,
    user: Uuid,
    source: &str,
    filename: Option<String>,
    content: Option<Vec<u8>>,
    text: Option<String>,
    size: usize,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let digest: [u8; 32] = match (&content, &text) {
        (Some(bytes), _) => Sha256::digest(bytes).into(),
        (None, Some(text)) => Sha256::digest(text.as_bytes()).into(),
        (None, None) => Sha256::digest([]).into(),
    };
    let mut transaction = db::as_user(&state.pool, user).await.map_err(database)?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO documents (user_id, kind, source, filename, size_bytes, sha256, content, text)
         VALUES ($1, 'cv', $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(user)
    .bind(source)
    .bind(&filename)
    .bind(i32::try_from(size).unwrap_or(i32::MAX))
    .bind(&digest[..])
    .bind(content)
    .bind(text)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    // The newest few are kept, and the newest one that was read (it is the CV in use until a
    // newer one is read); older files and their text are deleted, so adding CV after CV does
    // not fill the disk.
    sqlx::query(
        "DELETE FROM documents WHERE user_id = $1 AND kind = 'cv'
           AND id NOT IN (SELECT id FROM documents WHERE user_id = $1 AND kind = 'cv'
                          ORDER BY created_at DESC, id DESC LIMIT $2)
           AND id IS DISTINCT FROM (SELECT id FROM documents
                                    WHERE user_id = $1 AND kind = 'cv' AND status = 'done'
                                    ORDER BY created_at DESC, id DESC LIMIT 1)",
    )
    .bind(user)
    .bind(KEPT)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    // Question 10 is answered by a CV when the nine before it are.
    let profile = crate::profile::load(&mut transaction, user)
        .await
        .map_err(database)?;
    if profile.next_step() == profile::questions::TOTAL {
        sqlx::query(
            "UPDATE profiles SET cv_later = false, completed_at = coalesce(completed_at, now()),
                version = version + 1
             WHERE user_id = $1",
        )
        .bind(user)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    }
    transaction.commit().await.map_err(database)?;
    tracing::info!(document = %id, source, "a CV was received");
    let reader = state.clone();
    tokio::spawn(async move { read(&reader, user, id).await });
    Ok((
        StatusCode::ACCEPTED,
        Json(
            json!({ "document": { "id": id, "filename": filename, "status": "received", "problem": null } }),
        ),
    ))
}

async fn set_status(
    state: &AppState,
    user: Uuid,
    id: Uuid,
    status: &str,
    problem: Option<&str>,
) -> Result<(), sqlx::Error> {
    let mut transaction = db::as_user(&state.pool, user).await?;
    sqlx::query("UPDATE documents SET status = $3, problem = $4 WHERE id = $2 AND user_id = $1")
        .bind(user)
        .bind(id)
        .bind(status)
        .bind(problem)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await
}

const COULD_NOT_READ: &str = "We couldn't read this CV. Try a PDF, or paste the text.";
const LATER: &str = "We'll read your CV shortly. You can carry on.";
const NOT_THIS_TIME: &str =
    "We couldn't read your CV this time. Upload it again later, or paste the text.";

/// How many times a provider is asked to read one CV before it is given up: the first try,
/// then the worker's, each later than the one before (`queued`).
pub const MAX_ATTEMPTS: i16 = 5;

/// Reads one document into the evidence profile. Never panics the server: every failure
/// becomes the document's status.
pub async fn read(state: &AppState, user: Uuid, id: Uuid) {
    if read_inner(state, user, id).await.is_ok() {
        return;
    }
    // The usual cause is no fault at all: the person deleted the CV's account while it was
    // being read. Only a document that is still there is a problem worth an alert.
    if gone(state, id).await {
        tracing::info!(document = %id, "a CV's account was deleted while it was read");
        return;
    }
    tracing::error!(alert = true, document = %id, "a CV could not be read: database");
    let _ = set_status(state, user, id, "failed", Some(COULD_NOT_READ)).await;
}

/// Whether the document no longer exists (asked as the system: its owner may be gone too).
async fn gone(state: &AppState, id: Uuid) -> bool {
    let Ok(mut transaction) = db::as_system(&state.pool).await else {
        return false;
    };
    let exists: Result<bool, sqlx::Error> =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM documents WHERE id = $1)")
            .bind(id)
            .fetch_one(&mut *transaction)
            .await;
    matches!(exists, Ok(false))
}

async fn read_inner(state: &AppState, user: Uuid, id: Uuid) -> Result<(), sqlx::Error> {
    let mut transaction = db::as_user(&state.pool, user).await?;
    let (source, content, text, attempts): (String, Option<Vec<u8>>, Option<String>, i16) = sqlx::query_as(
        "UPDATE documents SET status = 'reading', attempts = attempts + 1 WHERE id = $2 AND user_id = $1
         RETURNING source, content, text, attempts",
    )
    .bind(user)
    .bind(id)
    .fetch_one(&mut *transaction)
    .await?;
    transaction.commit().await?;

    set_status(state, user, id, "understanding", None).await?;
    let source = match (source.as_str(), &content, &text) {
        (_, _, Some(text)) => Source::Text(text),
        ("pdf", Some(bytes), None) => Source::Pdf(bytes),
        _ => {
            set_status(state, user, id, "failed", Some(COULD_NOT_READ)).await?;
            return Ok(());
        }
    };
    match cv::read(&state.ai, user, source).await {
        Ok(evidence) => store(state, user, id, &evidence).await,
        // No provider was asked (no route, a ceiling): the CV waits, and the try is not
        // counted, so it is still read on the day a key or a new month arrives.
        Err(ai::AiError::Unavailable | ai::AiError::OverBudget(_)) => {
            let mut transaction = db::as_user(&state.pool, user).await?;
            sqlx::query(
                "UPDATE documents SET status = 'queued', problem = $3, attempts = attempts - 1
                 WHERE id = $2 AND user_id = $1",
            )
            .bind(user)
            .bind(id)
            .bind(LATER)
            .execute(&mut *transaction)
            .await?;
            transaction.commit().await
        }
        // The provider refused or kept failing: not the CV's fault. The worker tries again,
        // later each time, and only then is the person asked to upload it again.
        Err(ai::AiError::Failed(_)) if attempts < MAX_ATTEMPTS => {
            tracing::warn!(document = %id, attempts, "a CV could not be read now; it waits");
            set_status(state, user, id, "queued", Some(LATER)).await
        }
        Err(ai::AiError::Failed(_)) => {
            tracing::warn!(alert = true, document = %id, "a CV was given up: the provider kept failing");
            set_status(state, user, id, "failed", Some(NOT_THIS_TIME)).await
        }
        Err(ai::AiError::Invalid(_)) => {
            // The error can quote the CV (an employer name): only the fact is logged.
            tracing::warn!(document = %id, "a CV was not read");
            set_status(state, user, id, "failed", Some(COULD_NOT_READ)).await
        }
    }
}

/// Replaces the user's evidence with what this document says, one row per line.
async fn store(
    state: &AppState,
    user: Uuid,
    id: Uuid,
    evidence: &Evidence,
) -> Result<(), sqlx::Error> {
    let mut rows: Vec<(&str, String, Value)> = Vec::new();
    if let Some(summary) = evidence.summary.as_ref().filter(|s| !s.trim().is_empty()) {
        rows.push(("summary", summary.clone(), json!({})));
    }
    for (n, job) in evidence.experience.iter().enumerate() {
        let details = json!({ "job": n, "employer": job.employer, "title": job.title, "start": job.start, "end": job.end });
        rows.push((
            "experience",
            format!("{} at {}", job.title, job.employer),
            details.clone(),
        ));
        for line in job.lines.iter().filter(|line| !line.trim().is_empty()) {
            rows.push(("experience", line.clone(), details.clone()));
        }
    }
    for school in &evidence.education {
        let text = match &school.credential {
            Some(credential) => format!("{credential}, {}", school.institution),
            None => school.institution.clone(),
        };
        rows.push(("education", text, json!({ "year": school.year })));
    }
    for skill in evidence.skills.iter().filter(|s| !s.trim().is_empty()) {
        rows.push(("skill", skill.clone(), json!({})));
    }
    for (n, project) in evidence.projects.iter().enumerate() {
        rows.push(("project", project.name.clone(), json!({ "project": n })));
        for line in project.lines.iter().filter(|line| !line.trim().is_empty()) {
            rows.push(("project", line.clone(), json!({ "project": n })));
        }
    }
    let mut transaction = db::as_user(&state.pool, user).await?;
    db::one_at_a_time(&mut transaction, db::OneAtATime::Evidence, user).await?;
    sqlx::query(
        "UPDATE documents SET status = 'done', problem = NULL, evidence = $3 WHERE id = $2 AND user_id = $1",
    )
    .bind(user)
    .bind(id)
    .bind(serde_json::to_value(evidence).unwrap_or_default())
    .execute(&mut *transaction)
    .await?;
    // The evidence lines are those of the newest CV that has been read. Two uploaded close
    // together can finish in either order: the older one, finishing last, replaces nothing.
    let newest: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS (
           SELECT 1 FROM documents newer JOIN documents this ON this.id = $2
           WHERE newer.user_id = $1 AND newer.status = 'done'
             AND (newer.created_at, newer.id) > (this.created_at, this.id))",
    )
    .bind(user)
    .bind(id)
    .fetch_one(&mut *transaction)
    .await?;
    if newest {
        sqlx::query("DELETE FROM evidence_items WHERE user_id = $1")
            .bind(user)
            .execute(&mut *transaction)
            .await?;
        for (position, (kind, text, details)) in rows.into_iter().enumerate() {
            sqlx::query(
                "INSERT INTO evidence_items (user_id, document_id, kind, position, text, details)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(user)
            .bind(id)
            .bind(kind)
            .bind(i32::try_from(position).unwrap_or(i32::MAX))
            .bind(text)
            .bind(details)
            .execute(&mut *transaction)
            .await?;
        }
    }
    // A new evidence profile is a new profile version: match reasons are cached by it.
    sqlx::query("UPDATE profiles SET version = version + 1 WHERE user_id = $1")
        .bind(user)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await
}

/// The latest CV: id, file name, status, problem, evidence.
type LatestRow = (Uuid, Option<String>, String, Option<String>, Option<Value>);

/// `GET /api/v1/profile/cv`: the latest CV, its stage, and once read the evidence and the
/// profile strength.
pub async fn show(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let latest: Option<LatestRow> = sqlx::query_as(
        "SELECT id, filename, status, problem, evidence FROM documents
         WHERE user_id = $1 AND kind = 'cv' ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(user.id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    let Some((id, filename, status, problem, evidence)) = latest else {
        return Ok(Json(
            json!({ "document": null, "evidence": null, "strength": null }),
        ));
    };
    let evidence: Option<Evidence> = evidence.and_then(|value| serde_json::from_value(value).ok());
    let strength = evidence.as_ref().map(|evidence| {
        let (percent, tips) = cv::strength(evidence);
        json!({ "percent": percent, "tips": tips })
    });
    Ok(Json(json!({
        "document": { "id": id, "filename": filename, "status": status, "problem": problem },
        "evidence": evidence,
        "strength": strength,
    })))
}

/// The documents waiting for a model, oldest first: the worker retries them (M1-08).
pub async fn queued(pool: &sqlx::PgPool, limit: i64) -> Result<Vec<(Uuid, Uuid)>, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    // Later after each counted try: at once, then after 1, 4, 9 and 16 minutes, which
    // covers half an hour of a provider being down.
    let rows = sqlx::query_as(
        "SELECT user_id, id FROM documents
         WHERE status = 'queued' AND attempts < $2
           AND updated_at <= now() - make_interval(mins => attempts * attempts)
         ORDER BY created_at LIMIT $1",
    )
    .bind(limit)
    .bind(MAX_ATTEMPTS)
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::Arc;
    use std::time::Duration;

    use ai::testing::Scripted;
    use axum::body::Body;
    use axum::http::{Request, header};

    use super::*;
    use crate::db::tests::TestDb;
    use crate::test_support::{body_json, send};

    const ANSWER: &str = "{\"summary\": \"Data scientist\", \"experience\": [{\"employer\": \"Shopify\", \"title\": \"Data scientist\", \"start\": \"2019-03\", \"end\": \"present\", \"lines\": [\"Built churn models\", \"Ran A/B tests\"]}], \"education\": [{\"institution\": \"University of Toronto\", \"credential\": \"BSc\", \"year\": \"2018\"}], \"skills\": [\"Python\", \"SQL\"], \"projects\": []}";

    const CV: &str = "Ada Lovelace, data scientist. Shopify, March 2019 to now: built churn models, ran A/B tests. \
                      BSc, University of Toronto, 2018. Python, SQL. Toronto, Ontario.";

    fn state(
        db: &TestDb,
        replies: Vec<Result<ai::Reply, ai::ProviderError>>,
    ) -> (AppState, Arc<Scripted>) {
        let provider = Scripted::new("main", replies);
        let gateway = ai::Gateway::new(
            vec![provider.clone()],
            Arc::new(ai::MemoryLedger::default()),
            crate::DEFAULT_CEILINGS,
        );
        (AppState::with_gateway(db.pool.clone(), gateway), provider)
    }

    fn app(state: &AppState) -> axum::Router {
        crate::with_middleware(crate::routes(state.clone()))
    }

    async fn signed_up(state: &AppState, email: &str) -> (String, Uuid) {
        let body =
            json!({ "email": email, "password": "a long enough password", "age_confirmed": true });
        let request = Request::post("/api/v1/auth/sign-up")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = send(app(state), request).await;
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let id = body_json(response).await["user"]["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        (cookie, id)
    }

    async fn nine_answers(db: &TestDb, user: Uuid) {
        sqlx::query(
            "INSERT INTO profiles (user_id, search_stage, work_status, role_ids, experience, location_mode,
               employer_kind, pay_floor, agent_mode, weekly_applications)
             VALUES ($1, 'now', 'citizen_pr', '{data-scientist}', 'mid', 'remote', 'startup', 100000, 'copilot', 5)",
        )
        .bind(user)
        .execute(&db.admin)
        .await
        .unwrap();
    }

    async fn upload(
        state: &AppState,
        cookie: &str,
        bytes: Vec<u8>,
        name: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut request = Request::put("/api/v1/profile/cv").header(header::COOKIE, cookie);
        if let Some(name) = name {
            request = request.header("x-filename", name);
        }
        let response = send(app(state), request.body(Body::from(bytes)).unwrap()).await;
        (response.status(), body_json(response).await)
    }

    async fn paste_text(state: &AppState, cookie: &str, text: &str) -> (StatusCode, Value) {
        let request = Request::post("/api/v1/profile/cv/text")
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "text": text }).to_string()))
            .unwrap();
        let response = send(app(state), request).await;
        (response.status(), body_json(response).await)
    }

    async fn current(state: &AppState, cookie: &str) -> Value {
        let request = Request::get("/api/v1/profile/cv")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        body_json(send(app(state), request).await).await
    }

    /// Polls until the CV has left the stages in progress.
    async fn settled(state: &AppState, cookie: &str) -> Value {
        for _ in 0..200 {
            let body = current(state, cookie).await;
            if matches!(
                body["document"]["status"].as_str(),
                Some("done" | "queued" | "failed")
            ) {
                return body;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the CV was not read in time");
    }

    fn docx(text: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
            zip.start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            let xml = format!(
                "<w:document xmlns:w=\"x\"><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:body></w:document>"
            );
            zip.write_all(xml.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        bytes
    }

    #[tokio::test]
    async fn old_cvs_are_deleted_but_never_the_newest_one_that_was_read() {
        let db = TestDb::migrated().await;
        // One good reading, then the model is gone: every later CV waits as queued.
        let (state, _) = state(&db, vec![Scripted::text(ANSWER)]);
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        nine_answers(&db, ada).await;
        paste_text(&state, &cookie, CV).await;
        assert_eq!(settled(&state, &cookie).await["document"]["status"], "done");
        for n in 0..6 {
            let (status, _) = paste_text(&state, &cookie, &format!("{CV}\nVersion {n}")).await;
            assert_eq!(status, StatusCode::ACCEPTED);
            settled(&state, &cookie).await;
        }
        let kept: Vec<(String, String)> = sqlx::query_as(
            "SELECT status, right(text, 9) FROM documents WHERE user_id = $1 ORDER BY created_at, id",
        )
        .bind(ada)
        .fetch_all(&db.admin)
        .await
        .unwrap();
        let statuses: Vec<&str> = kept.iter().map(|(status, _)| status.as_str()).collect();
        // The one that was read, and the newest three; the three between are gone.
        assert_eq!(statuses.len(), 4, "{kept:?}");
        assert_eq!(statuses[0], "done");
        assert_eq!(
            kept[1..]
                .iter()
                .map(|(_, end)| end.as_str())
                .collect::<Vec<_>>(),
            ["Version 3", "Version 4", "Version 5"]
        );
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_pasted_cv_is_read_into_evidence_and_completes_the_profile() {
        let db = TestDb::migrated().await;
        let (state, provider) = state(&db, vec![Scripted::text(ANSWER)]);
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        assert_eq!(current(&state, &cookie).await["document"], Value::Null);
        nine_answers(&db, ada).await;

        let (status, body) = paste_text(&state, &cookie, CV).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        assert_eq!(body["document"]["status"], "received");
        let read = settled(&state, &cookie).await;
        assert_eq!(read["document"]["status"], "done", "{read}");
        assert_eq!(read["evidence"]["experience"][0]["employer"], "Shopify");
        assert_eq!(read["strength"]["percent"], 54);
        assert_eq!(read["strength"]["tips"].as_array().unwrap().len(), 2);
        assert!(
            matches!(&provider.asked()[0].1[0], ai::Part::Text(text) if text.contains("churn models"))
        );

        let items: Vec<(String, String)> =
            sqlx::query_as("SELECT kind, text FROM evidence_items ORDER BY position")
                .fetch_all(&db.admin)
                .await
                .unwrap();
        assert_eq!(items[0], ("summary".into(), "Data scientist".into()));
        assert_eq!(
            items[1],
            ("experience".into(), "Data scientist at Shopify".into())
        );
        assert!(items.contains(&("skill".into(), "SQL".into())));
        assert!(items.contains(&("education".into(), "BSc, University of Toronto".into())));
        let (complete, cv_later): (bool, bool) =
            sqlx::query_as("SELECT completed_at IS NOT NULL, cv_later FROM profiles")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert!(complete && !cv_later);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_pdf_read_by_the_extractor_reaches_the_model_as_text() {
        let db = TestDb::migrated().await;
        let (mut state, provider) = state(&db, vec![Scripted::text(ANSWER)]);
        // A stand-in for `app extract`: answers the CV's text, whatever it is given.
        let dir = std::env::temp_dir().join(format!("oria-extract-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("app");
        std::fs::write(
            &program,
            format!("#!/bin/sh\ncat >/dev/null\nprintf '%s' '{CV}'\n"),
        )
        .unwrap();
        let mut permissions = std::fs::metadata(&program).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
        std::fs::set_permissions(&program, permissions).unwrap();
        state.extractor = Some(program);
        let (cookie, _) = signed_up(&state, "ada@example.ca").await;

        let (status, _) = upload(&state, &cookie, b"%PDF-1.7 a cv".to_vec(), None).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(settled(&state, &cookie).await["document"]["status"], "done");
        let (source, text): (String, Option<String>) =
            sqlx::query_as("SELECT source, text FROM documents")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!((source.as_str(), text.as_deref()), ("pdf", Some(CV)));
        let asked = provider.asked();
        assert!(
            asked[0]
                .1
                .iter()
                .all(|part| !matches!(part, ai::Part::Pdf(_))),
            "no PDF sent"
        );
        assert!(
            asked[0]
                .1
                .iter()
                .any(|part| matches!(part, ai::Part::Text(text) if text.contains("Ada Lovelace")))
        );
        std::fs::remove_dir_all(dir).unwrap();
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn rtf_and_plain_text_files_are_read_here() {
        let db = TestDb::migrated().await;
        let (state, _) = state(&db, vec![Scripted::text(ANSWER), Scripted::text(ANSWER)]);
        let (cookie, _) = signed_up(&state, "ada@example.ca").await;
        let rtf = format!("{{\\rtf1\\ansi {CV}\\par}}");
        for (bytes, source) in [(rtf.into_bytes(), "rtf"), (CV.as_bytes().to_vec(), "text")] {
            let (status, body) = upload(&state, &cookie, bytes, None).await;
            assert_eq!(status, StatusCode::ACCEPTED, "{body}");
            assert_eq!(settled(&state, &cookie).await["document"]["status"], "done");
            let stored: (String, Option<String>) = sqlx::query_as(
                "SELECT source, text FROM documents ORDER BY created_at DESC LIMIT 1",
            )
            .fetch_one(&db.admin)
            .await
            .unwrap();
            assert_eq!((stored.0.as_str(), stored.1.as_deref()), (source, Some(CV)));
        }
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_word_file_is_read_as_text_and_a_pdf_goes_to_the_model_whole() {
        let db = TestDb::migrated().await;
        let (state, provider) = state(&db, vec![Scripted::text(ANSWER), Scripted::text(ANSWER)]);
        let (cookie, _) = signed_up(&state, "ada@example.ca").await;

        let (status, body) =
            upload(&state, &cookie, docx(CV), Some("..%2Fcv%20Ad%C3%A1.docx")).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        assert_eq!(body["document"]["filename"], "cv Adá.docx");
        assert_eq!(settled(&state, &cookie).await["document"]["status"], "done");
        let (source, text): (String, Option<String>) =
            sqlx::query_as("SELECT source, text FROM documents")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(source, "docx");
        assert!(text.unwrap().starts_with("Ada Lovelace"));

        let (status, _) = upload(&state, &cookie, b"%PDF-1.7 a cv".to_vec(), None).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(settled(&state, &cookie).await["document"]["status"], "done");
        assert!(
            matches!(&provider.asked()[1].1[0], ai::Part::Pdf(bytes) if bytes.starts_with(b"%PDF"))
        );
        // The newest CV replaces the evidence of the one before.
        let documents: i64 =
            sqlx::query_scalar("SELECT count(DISTINCT document_id) FROM evidence_items")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(documents, 1);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn files_that_are_not_a_cv_are_refused_at_once() {
        let db = TestDb::migrated().await;
        let (state, _) = state(&db, vec![]);
        let (cookie, _) = signed_up(&state, "ada@example.ca").await;
        let too_big = {
            let mut bytes = b"%PDF-".to_vec();
            bytes.resize(profile::cv::MAX_FILE_BYTES + 1, b' ');
            bytes
        };
        for (bytes, status, words) in [
            (
                b"<html>hello</html>".to_vec(),
                StatusCode::UNPROCESSABLE_ENTITY,
                "OpenDocument (.odt), RTF or text file",
            ),
            // A text file with a word in it is no more a CV than a pasted word.
            (
                b"hello".to_vec(),
                StatusCode::UNPROCESSABLE_ENTITY,
                "too little text",
            ),
            (
                vec![0xD0, 0xCF, 0x11, 0xE0, 1, 2],
                StatusCode::UNPROCESSABLE_ENTITY,
                ".doc",
            ),
            (docx(""), StatusCode::UNPROCESSABLE_ENTITY, "no text"),
            (too_big, StatusCode::PAYLOAD_TOO_LARGE, "10 MB"),
        ] {
            let (got, body) = upload(&state, &cookie, bytes, None).await;
            assert_eq!(got, status, "{body}");
            assert!(
                body["error"]["message"].as_str().unwrap().contains(words),
                "{body}"
            );
        }
        let (status, body) = paste_text(&state, &cookie, "too short").await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("unreadable_cv"))
        );
        let anonymous = send(
            app(&state),
            Request::put("/api/v1/profile/cv")
                .body(Body::from("%PDF-"))
                .unwrap(),
        )
        .await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM documents")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(stored, 0);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn without_a_model_the_cv_waits_and_a_failed_read_says_what_to_do() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, _) = signed_up(&state, "ada@example.ca").await;
        paste_text(&state, &cookie, CV).await;
        let waiting = settled(&state, &cookie).await;
        assert_eq!(waiting["document"]["status"], "queued");
        assert_eq!(waiting["document"]["problem"], LATER);
        assert_eq!(waiting["strength"], Value::Null);
        assert_eq!(queued(&db.pool, 10).await.unwrap().len(), 1);
        // Waiting for a key is not a try: the CV is still read on the day one arrives.
        let (user, document) = queued(&db.pool, 10).await.unwrap()[0];
        for _ in 0..MAX_ATTEMPTS + 2 {
            read(&state, user, document).await;
        }
        let attempts: i16 = sqlx::query_scalar("SELECT attempts FROM documents")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(attempts, 0);
        assert_eq!(queued(&db.pool, 10).await.unwrap().len(), 1);

        // A model that answers, but never with what the CV says: the CV is at fault.
        let (state, _) = self::state(&db, vec![Scripted::text("not JSON"); 8]);
        let (cookie, _) = signed_up(&state, "grace@example.ca").await;
        paste_text(&state, &cookie, CV).await;
        let failed = settled(&state, &cookie).await;
        assert_eq!(failed["document"]["status"], "failed");
        assert_eq!(failed["document"]["problem"], COULD_NOT_READ);
        // Grace never sees Ada's CV.
        assert_eq!(
            current(&state, &cookie).await["document"]["status"],
            "failed"
        );
        db.drop_schema().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn cvs_read_at_once_leave_the_evidence_of_the_newest_only() {
        let db = TestDb::migrated().await;
        let (state, _) = state(&db, vec![]);
        let (_, ada) = signed_up(&state, "ada@example.ca").await;
        // Six CVs uploaded close together (a double tap, an impatient second try).
        let mut documents = Vec::new();
        for n in 0..6 {
            let id: Uuid = sqlx::query_scalar(
                "INSERT INTO documents (user_id, kind, source, size_bytes, sha256, text, status, created_at)
                 VALUES ($1, 'cv', 'pasted', 1, sha256($2::text::bytea), 'x', 'understanding',
                         now() + make_interval(secs => $3))
                 RETURNING id",
            )
            .bind(ada)
            .bind(n.to_string())
            .bind(f64::from(n))
            .fetch_one(&db.admin)
            .await
            .unwrap();
            documents.push(id);
        }
        let evidence = |n: usize| Evidence {
            skills: vec![format!("skill of CV {n}"), "SQL".into()],
            ..Evidence::default()
        };
        // They finish in no particular order, the newest in the middle of the others.
        let finishing: Vec<_> = [3, 5, 0, 4, 1, 2]
            .into_iter()
            .map(|n| {
                let (state, id, evidence) = (state.clone(), documents[n], evidence(n));
                tokio::spawn(async move { store(&state, ada, id, &evidence).await })
            })
            .collect();
        for one in finishing {
            one.await.unwrap().expect("no store fails");
        }
        let lines: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT document_id, text FROM evidence_items ORDER BY position")
                .fetch_all(&db.admin)
                .await
                .unwrap();
        assert_eq!(
            lines,
            [
                (documents[5], "skill of CV 5".to_owned()),
                (documents[5], "SQL".to_owned())
            ],
            "one CV's lines, the newest's, whatever order they finished in"
        );
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_provider_that_refuses_is_tried_again_later_and_only_then_given_up() {
        let db = TestDb::migrated().await;
        let refusals = (0..MAX_ATTEMPTS)
            .map(|_| Err(ai::ProviderError::Permanent("status 401".into())))
            .collect();
        let (state, _) = state(&db, refusals);
        let (cookie, user) = signed_up(&state, "ada@example.ca").await;
        paste_text(&state, &cookie, CV).await;
        // A refusal by the provider (a wrong key, an outage) is not the CV's fault: it waits.
        let waiting = settled(&state, &cookie).await;
        assert_eq!(waiting["document"]["status"], "queued");
        assert_eq!(waiting["document"]["problem"], LATER);
        // Not at once: the next try comes a minute after the first.
        assert!(queued(&db.pool, 10).await.unwrap().is_empty());
        // `updated_at` is kept by a trigger, so the test turns it off to move the clock.
        let pool = &db.admin;
        let later = |minutes: i32| async move {
            let mut admin = pool.begin().await.unwrap();
            sqlx::query("ALTER TABLE documents DISABLE TRIGGER USER")
                .execute(&mut *admin)
                .await
                .unwrap();
            sqlx::query("UPDATE documents SET updated_at = now() - make_interval(mins => $1)")
                .bind(minutes)
                .execute(&mut *admin)
                .await
                .unwrap();
            sqlx::query("ALTER TABLE documents ENABLE TRIGGER USER")
                .execute(&mut *admin)
                .await
                .unwrap();
            admin.commit().await.unwrap();
        };
        later(1).await;
        let waiting_documents = queued(&db.pool, 10).await.unwrap();
        assert_eq!(waiting_documents.len(), 1);
        let (_, document) = waiting_documents[0];
        // Each later try waits longer; after the last, the person is asked to come back.
        for attempt in 2..=MAX_ATTEMPTS {
            later(60).await;
            read(&state, user, document).await;
            let now = current(&state, &cookie).await;
            if attempt < MAX_ATTEMPTS {
                assert_eq!(now["document"]["status"], "queued", "attempt {attempt}");
            } else {
                assert_eq!(now["document"]["status"], "failed");
                assert_eq!(now["document"]["problem"], NOT_THIS_TIME);
            }
        }
        later(600).await;
        assert!(queued(&db.pool, 10).await.unwrap().is_empty(), "given up");
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_database_failure_while_reading_marks_nothing_and_does_not_panic() {
        let db = TestDb::migrated().await;
        let (state, _) = state(&db, vec![]);
        // A document that does not exist (its account was deleted while it waited): the
        // read fails inside, quietly, and nothing is written.
        read(&state, Uuid::now_v7(), Uuid::now_v7()).await;
        let (documents, evidence): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM documents), (SELECT count(*) FROM evidence_items)",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!((documents, evidence), (0, 0));
        db.drop_schema().await;
    }

    #[test]
    fn file_names_are_reduced_to_a_plain_name() {
        let named = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert("x-filename", value.parse().unwrap());
            filename(&headers)
        };
        assert_eq!(named("C%3A%5Cusers%5Ccv.pdf"), Some("cv.pdf".into()));
        assert_eq!(named("%2F%2F"), None);
        assert_eq!(named("%ZZ"), None);
        assert_eq!(named("%E2%28"), None);
        assert_eq!(named("a%0Ab.pdf"), Some("ab.pdf".into()));
        assert_eq!(named(&"x".repeat(300)).unwrap().len(), 255);
        assert_eq!(filename(&HeaderMap::new()), None);
    }
}

//! Many requests at once: the same person in several tabs, and many people together. Each
//! test fires its requests on a runtime with several threads, so they reach the database at
//! the same time, and then checks what was stored, not only what was answered.

use std::collections::HashSet;

use axum::body::Body;
use axum::http::{Request, header};
use serde_json::{Value, json};
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::AppState;
use crate::db::tests::TestDb;
use crate::matching::tests::{posting, ready, signed_up};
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

/// Sends every request at once and answers their statuses and bodies, in the order given.
async fn at_once(
    state: &AppState,
    requests: Vec<(String, &'static str, String, Option<Value>)>,
) -> Vec<(u16, Value)> {
    let mut running = JoinSet::new();
    for (index, (cookie, method, path, body)) in requests.into_iter().enumerate() {
        let state = state.clone();
        running.spawn(async move { (index, call(&state, &cookie, method, &path, body).await) });
    }
    let mut answers = vec![(0, Value::Null); running.len()];
    while let Some(done) = running.join_next().await {
        let (index, answer) = done.unwrap();
        answers[index] = answer;
    }
    answers
}

/// A server as it runs: the feature switches read from their table, as at start-up.
async fn server(db: &TestDb) -> AppState {
    let state = AppState::new(db.pool.clone());
    assert!(state.flags.refresh(&db.admin).await);
    state
}

async fn matched(db: &TestDb, user: Uuid, job: Uuid) {
    sqlx::query(
        "INSERT INTO matches (user_id, job_id, profile_version, rank, reason) VALUES ($1, $2, 1, 0, 'Fits.')",
    )
    .bind(user)
    .bind(job)
    .execute(&db.admin)
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_address_signed_up_from_ten_places_at_once_is_one_account() {
    let db = TestDb::migrated().await;
    let state = server(&db).await;
    let body = json!({ "email": "ada@example.ca", "password": "a long enough password", "age_confirmed": true });
    let requests = (0..10)
        .map(|_| {
            (
                String::new(),
                "POST",
                "/api/v1/auth/sign-up".to_owned(),
                Some(body.clone()),
            )
        })
        .collect();
    let mut statuses: Vec<u16> = at_once(&state, requests)
        .await
        .into_iter()
        .map(|(status, _)| status)
        .collect();
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409, 409, 409, 409, 409, 409, 409, 409, 409]);
    let (users, sessions): (i64, i64) =
        sqlx::query_as("SELECT (SELECT count(*) FROM users), (SELECT count(*) FROM sessions)")
            .fetch_one(&db.admin)
            .await
            .unwrap();
    assert_eq!((users, sessions), (1, 1));
    db.drop_schema().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_first_application_for_a_role_from_many_tabs_at_once_is_one_application() {
    let db = TestDb::migrated().await;
    let state = server(&db).await;
    let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
    let job = posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
    matched(&db, ada, job).await;
    let path = format!("/api/v1/applications/{job}");
    // Ten tabs say "applied" at once, and five more say "interview".
    let requests = (0..15)
        .map(|n| {
            let stage = if n < 10 { "sent" } else { "interview" };
            (
                cookie.clone(),
                "PUT",
                path.clone(),
                Some(json!({ "stage": stage })),
            )
        })
        .collect();
    for (status, body) in at_once(&state, requests).await {
        assert_eq!(status, 200, "{body}");
    }
    let (applications, events, stage): (i64, i64, String) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM applications), (SELECT count(*) FROM application_events),
                (SELECT stage FROM applications)",
    )
    .fetch_one(&db.admin)
    .await
    .unwrap();
    assert_eq!(applications, 1);
    // Each kept change of stage is a real change: never two rows in a row with one stage.
    let history: Vec<String> =
        sqlx::query_scalar("SELECT stage FROM application_events ORDER BY at, id")
            .fetch_all(&db.admin)
            .await
            .unwrap();
    assert_eq!(history.len() as i64, events);
    assert!(
        history.windows(2).all(|pair| pair[0] != pair[1]),
        "{history:?}"
    );
    assert_eq!(history.last(), Some(&stage));
    db.drop_schema().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn people_who_claim_the_same_new_company_at_once_share_one_company() {
    let db = TestDb::migrated().await;
    let state = server(&db).await;
    let mut cookies = Vec::new();
    for n in 0..8 {
        cookies.push(
            signed_up(&state, &format!("recruiter{n}@northwind.example"))
                .await
                .0,
        );
    }
    let requests = cookies
        .iter()
        .map(|cookie| {
            (
                cookie.clone(),
                "POST",
                "/api/v1/employer/companies".to_owned(),
                Some(json!({ "name": "Northwind Traders" })),
            )
        })
        .collect();
    for (status, body) in at_once(&state, requests).await {
        assert_eq!(status, 201, "{body}");
    }
    let (companies, members): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM companies WHERE slug = 'northwind-traders'), (SELECT count(*) FROM company_members)",
    )
    .fetch_one(&db.admin)
    .await
    .unwrap();
    assert_eq!((companies, members), (1, 8));
    db.drop_schema().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_limits_on_companies_and_postings_hold_when_asked_past_them_at_once() {
    let db = TestDb::migrated().await;
    let state = server(&db).await;
    let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
    let requests = (0..10)
        .map(|n| {
            (
                cookie.clone(),
                "POST",
                "/api/v1/employer/companies".to_owned(),
                Some(json!({ "name": format!("Company {n}") })),
            )
        })
        .collect();
    let answers = at_once(&state, requests).await;
    let made = answers.iter().filter(|(status, _)| *status == 201).count();
    let refused = answers
        .iter()
        .filter(|(status, body)| *status == 409 && body["error"]["code"] == "too_many_companies")
        .count();
    assert_eq!((made, refused), (3, 7), "{answers:?}");
    let held: i64 = sqlx::query_scalar("SELECT count(*) FROM company_members WHERE user_id = $1")
        .bind(ada)
        .fetch_one(&db.admin)
        .await
        .unwrap();
    assert_eq!(held, 3);

    // A company two short of its limit, asked for ten postings at once: two are made.
    let company: Uuid =
        sqlx::query_scalar("SELECT company_id FROM company_members WHERE user_id = $1 LIMIT 1")
            .bind(ada)
            .fetch_one(&db.admin)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO employer_postings (company_id, details) SELECT $1, '{}' FROM generate_series(1, 198)",
    )
    .bind(company)
    .execute(&db.admin)
    .await
    .unwrap();
    let path = format!("/api/v1/employer/companies/{company}/postings");
    let requests = (0..10)
        .map(|_| {
            (
                cookie.clone(),
                "POST",
                path.clone(),
                Some(json!({ "title": "Analyst" })),
            )
        })
        .collect();
    let answers = at_once(&state, requests).await;
    assert_eq!(
        answers.iter().filter(|(status, _)| *status == 201).count(),
        2,
        "{answers:?}"
    );
    assert!(
        answers
            .iter()
            .all(|(status, _)| [201, 409].contains(status)),
        "{answers:?}"
    );
    let postings: i64 =
        sqlx::query_scalar("SELECT count(*) FROM employer_postings WHERE company_id = $1")
            .bind(company)
            .fetch_one(&db.admin)
            .await
            .unwrap();
    assert_eq!(postings, 200);
    db.drop_schema().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_person_in_many_tabs_at_once_ends_with_one_consistent_state() {
    let db = TestDb::migrated().await;
    let state = server(&db).await;
    let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
    ready(&db, ada, "citizen_pr").await;
    for n in 0..6 {
        posting(
            &db,
            &format!("Data Scientist {n}"),
            "Wealthsimple",
            json!({ "roles": ["data-scientist"] }),
        )
        .await;
    }
    // Every tab refreshes the matches, reads them, picks a format and keeps its details.
    let mut requests = Vec::new();
    for n in 0..12 {
        requests.push((
            cookie.clone(),
            "POST",
            "/api/v1/matches/refresh".to_owned(),
            Some(json!({})),
        ));
        requests.push((cookie.clone(), "GET", "/api/v1/matches".to_owned(), None));
        let contact = json!({ "name": format!("Ada {n}") });
        requests.push((
            cookie.clone(),
            "PUT",
            "/api/v1/cv".to_owned(),
            Some(json!({ "format": "modern", "contact": contact })),
        ));
    }
    for (status, body) in at_once(&state, requests).await {
        assert_eq!(status, 200, "{body}");
    }
    // One match per role, one run, one CV, whichever tab wrote last.
    let (matches, distinct, runs, cvs): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(DISTINCT job_id), (SELECT count(*) FROM match_runs), (SELECT count(*) FROM cvs)
         FROM matches WHERE user_id = $1",
    )
    .bind(ada)
    .fetch_one(&db.admin)
    .await
    .unwrap();
    assert_eq!(matches, distinct);
    assert!(matches >= 1);
    assert_eq!((runs, cvs), (1, 1));
    let (_, after) = call(&state, &cookie, "GET", "/api/v1/matches", None).await;
    let ids: HashSet<&str> = after["matches"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["id"].as_str())
        .collect();
    assert_eq!(ids.len(), after["matches"].as_array().unwrap().len());
    db.drop_schema().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_people_at_once_each_see_only_their_own() {
    let db = TestDb::migrated().await;
    let state = server(&db).await;
    let job = posting(
        &db,
        "Data Scientist",
        "Wealthsimple",
        json!({ "roles": ["data-scientist"] }),
    )
    .await;
    let mut people = Vec::new();
    for n in 0..16 {
        let (cookie, id) = signed_up(&state, &format!("person{n}@example.ca")).await;
        ready(&db, id, "citizen_pr").await;
        matched(&db, id, job).await;
        people.push((n, cookie, id));
    }
    // Everyone at once: their own CV details, their own stage for the same role.
    let stages = ["sent", "replied", "interview", "offer"];
    let mut requests = Vec::new();
    for (n, cookie, _) in &people {
        let contact = json!({ "name": format!("Person {n}") });
        requests.push((
            cookie.clone(),
            "PUT",
            "/api/v1/cv".to_owned(),
            Some(json!({ "contact": contact })),
        ));
        let stage = stages[n % stages.len()];
        requests.push((
            cookie.clone(),
            "PUT",
            format!("/api/v1/applications/{job}"),
            Some(json!({ "stage": stage })),
        ));
    }
    for (status, body) in at_once(&state, requests).await {
        assert_eq!(status, 200, "{body}");
    }
    // And everyone reads back at once: exactly what they set, nobody else's.
    let mut requests = Vec::new();
    for (_, cookie, _) in &people {
        requests.push((cookie.clone(), "GET", "/api/v1/cv".to_owned(), None));
        requests.push((
            cookie.clone(),
            "GET",
            "/api/v1/applications".to_owned(),
            None,
        ));
        requests.push((cookie.clone(), "GET", "/api/v1/me/export".to_owned(), None));
    }
    let answers = at_once(&state, requests).await;
    for (index, (n, _, _)) in people.iter().enumerate() {
        let (cv, applications, export) = (
            &answers[index * 3].1,
            &answers[index * 3 + 1].1,
            &answers[index * 3 + 2].1,
        );
        assert_eq!(cv["cv"]["contact"]["name"], format!("Person {n}"));
        assert_eq!(
            cv["cv"]["contact"]["email"],
            format!("person{n}@example.ca")
        );
        let listed = applications["applications"].as_array().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0]["stage"], stages[n % stages.len()]);
        assert_eq!(export["cv"]["contact"]["name"], format!("Person {n}"));
        assert_eq!(export["applications"].as_array().map(Vec::len), Some(1));
    }
    db.drop_schema().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn senders_at_the_same_moment_write_one_reminder_and_one_summary() {
    use crate::reminders::{send, send_summary};
    use notify::Reminder;
    let db = TestDb::migrated().await;
    let state = server(&db).await;
    let (_, ada) = signed_up(&state, "ada@example.ca").await;
    ready(&db, ada, "citizen_pr").await;
    posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
    crate::matching::run_for(&state, ada).await.unwrap();
    // Away four days, and signed up long enough ago for a summary to be due.
    sqlx::query(
        "UPDATE users SET last_seen_at = now() - interval '4 days', created_at = now() - interval '30 days'
         WHERE id = $1",
    )
    .bind(ada)
    .execute(&db.admin)
    .await
    .unwrap();
    let mut senders = JoinSet::new();
    for n in 0..6 {
        let state = state.clone();
        senders.spawn(async move {
            if n % 2 == 0 {
                send(&state, ada, Reminder::First, "https://app.example")
                    .await
                    .unwrap()
            } else {
                send_summary(&state, ada, "https://app.example")
                    .await
                    .unwrap()
            }
        });
    }
    let mut written = 0;
    while let Some(done) = senders.join_next().await {
        written += usize::from(done.unwrap());
    }
    let kinds: Vec<String> =
        sqlx::query_scalar("SELECT kind FROM emails WHERE user_id = $1 ORDER BY kind")
            .bind(ada)
            .fetch_all(&db.admin)
            .await
            .unwrap();
    // Three senders each: one reminder, and one summary at most, whoever came first.
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| kind.as_str() != crate::reminders::SUMMARY_KIND)
            .count(),
        1,
        "{kinds:?}"
    );
    assert!(
        kinds
            .iter()
            .filter(|kind| kind.as_str() == crate::reminders::SUMMARY_KIND)
            .count()
            <= 1,
        "{kinds:?}"
    );
    assert_eq!(written, kinds.len());
    db.drop_schema().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_person_refreshing_from_many_tabs_asks_the_model_once() {
    use std::sync::Arc;
    let db = TestDb::migrated().await;
    // A model that answers every call with the same ranking, and counts the calls.
    let (_, ada) = signed_up(&server(&db).await, "ada@example.ca").await;
    ready(&db, ada, "citizen_pr").await;
    let jobs: Vec<Uuid> = {
        let mut made = Vec::new();
        for n in 0..3 {
            made.push(
                posting(
                    &db,
                    &format!("Data Scientist {n}"),
                    "Wealthsimple",
                    json!({}),
                )
                .await,
            );
        }
        made
    };
    let answer = json!({ "matches": jobs.iter().map(|id| json!({ "job": id, "reason": "Your churn models fit their retention work." })).collect::<Vec<_>>() }).to_string();
    let provider = ai::testing::Scripted::new(
        "main",
        (0..10)
            .map(|_| ai::testing::Scripted::text(&answer))
            .collect(),
    );
    let gateway = ai::Gateway::new(
        vec![provider.clone() as Arc<dyn ai::ModelProvider>],
        crate::ai_ledger::DbLedger::new(db.pool.clone()),
        crate::DEFAULT_CEILINGS,
    );
    let state = AppState::with_gateway(db.pool.clone(), gateway);
    let mut tabs = JoinSet::new();
    for _ in 0..6 {
        let state = state.clone();
        tabs.spawn(async move { crate::matching::run_for(&state, ada).await.unwrap() });
    }
    while let Some(done) = tabs.join_next().await {
        done.unwrap();
    }
    assert_eq!(
        provider.asked().len(),
        1,
        "six tabs at once asked the model {} times",
        provider.asked().len()
    );
    let reasons: i64 =
        sqlx::query_scalar("SELECT count(*) FROM matches WHERE user_id = $1 AND by_model")
            .bind(ada)
            .fetch_one(&db.admin)
            .await
            .unwrap();
    assert_eq!(reasons, 3);
    db.drop_schema().await;
}

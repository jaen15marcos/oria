//! Routes, sessions, rate limits, request IDs, static files, health and server-sent events.

pub mod accounts;
pub mod ai_ledger;
pub mod applications;
pub mod cache;
pub mod companies;
#[cfg(test)]
mod concurrency_tests;
pub mod config;
pub mod connections;
pub mod cv;
pub mod data_rights;
pub mod db;
pub mod employers;
pub mod error;
pub mod extract;
pub mod flags;
pub mod headers;
pub mod health;
pub mod invites;
pub mod jobs_index;
pub mod limits;
pub mod logging;
pub mod matching;
pub mod numbers;
pub mod origin;
pub mod own_cv;
pub mod profile;
pub mod reference;
pub mod reminders;
pub mod reports;
pub mod request;
pub mod tailoring;
pub mod today;
pub mod worker;

use std::any::Any;
use std::path::Path;
use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{any, delete, get, post, put};
use axum::serve::{Listener, ListenerExt};
use tokio::signal::unix::{SignalKind, signal};
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::services::{ServeDir, ServeFile};

use crate::config::Config;
use crate::error::ApiError;

/// What every handler can reach: the database, the feature flags in use and the model
/// gateway.
#[derive(Clone)]
pub struct AppState {
    pub pool: sqlx::PgPool,
    pub flags: flags::LiveFlags,
    pub ai: std::sync::Arc<ai::Gateway>,
    /// The program that reads PDFs in a separate process (`app extract`, objective 19); `None`
    /// sends PDFs to the model whole.
    pub extractor: Option<std::path::PathBuf>,
    /// One matching run at a time for each person in this process (`matching::run_for`).
    pub runs: std::sync::Arc<PerPerson>,
    /// Sign-ups and CV uploads from one network address in the last hour (`limits`).
    pub limits: std::sync::Arc<limits::Limits>,
    /// How long a person's matches stand before a visit works them out again
    /// (`matching::refresh`). Zero: on every visit.
    pub matches_fresh: Duration,
    /// How long a person looking at the screen is kept waiting for the model's reasons before
    /// they are shown reasons written from the facts instead (`matching::refresh`).
    pub model_patience: Duration,
}

/// A lock for each person, so that one kind of work runs once at a time for them in this
/// process. Striped: a person's id picks one of a fixed number of locks, so nothing grows
/// with the number of people, and two people share a lock too rarely to notice.
pub struct PerPerson(Vec<tokio::sync::Mutex<()>>);

impl Default for PerPerson {
    fn default() -> Self {
        Self((0..1024).map(|_| tokio::sync::Mutex::new(())).collect())
    }
}

impl PerPerson {
    /// Waits for the person's turn and holds it until the guard is dropped.
    pub async fn turn(&self, person: uuid::Uuid) -> tokio::sync::MutexGuard<'_, ()> {
        let stripe = (person.as_u128() % self.0.len() as u128) as usize;
        self.0[stripe].lock().await
    }
}

/// The ceilings used when the configuration does not set them (spec 6.5, OWNER SET).
pub const DEFAULT_CEILINGS: ai::Ceilings = ai::Ceilings {
    user_daily_usd: 0.50,
    product_monthly_usd: 50.0,
};

impl AppState {
    /// Every flag is off until `flags` is first refreshed; the gateway has no route.
    pub fn new(pool: sqlx::PgPool) -> Self {
        let gateway = ai::Gateway::new(
            Vec::new(),
            ai_ledger::DbLedger::new(pool.clone()),
            DEFAULT_CEILINGS,
        );
        Self::with_gateway(pool, gateway)
    }

    /// The state with a given model gateway; every flag off until first refreshed.
    pub fn with_gateway(pool: sqlx::PgPool, gateway: ai::Gateway) -> Self {
        let flags = flags::LiveFlags::default();
        Self {
            pool,
            flags,
            ai: std::sync::Arc::new(gateway),
            extractor: None,
            runs: std::sync::Arc::default(),
            limits: std::sync::Arc::default(),
            matches_fresh: Duration::ZERO,
            model_patience: Duration::from_secs(10),
        }
    }
}

/// The whole application: the routes, then the built front end for every other path. The
/// front end routes in the browser, so an unknown path answers with `index.html`; an unknown
/// path under `/assets` does not, because a page sent where a script was asked for would be
/// kept as one (`cache`).
pub fn router(static_dir: &Path, state: AppState) -> Router {
    // The build leaves a Brotli and a gzip copy beside each text file (`web/scripts/compress.mjs`);
    // a browser that accepts one is sent it. Nothing is compressed per request.
    let index = ServeFile::new(static_dir.join("index.html"))
        .precompressed_br()
        .precompressed_gzip();
    let pages = ServeDir::new(static_dir)
        .precompressed_br()
        .precompressed_gzip()
        .fallback(index);
    // A directory here is a 404, not a redirect: inside `nest_service` the path has lost its
    // `/assets`, so the redirect `ServeDir` would build points outside it.
    let assets = ServeDir::new(static_dir.join("assets"))
        .precompressed_br()
        .precompressed_gzip()
        .append_index_html_on_directories(false);
    let front_end = Router::new()
        .nest_service("/assets", assets)
        .fallback_service(pages)
        .layer(axum::middleware::from_fn(cache::front_end));
    with_middleware(routes(state).fallback_service(front_end))
}

/// The routes the server answers itself. An unknown path under `/api` is an error, never
/// the front end.
fn routes(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(health::healthz))
        .route("/readyz", get(health::readyz))
        .route(
            "/api/v1/auth/sign-up",
            post(accounts::sign_up).layer(axum::middleware::from_fn_with_state(
                state.clone(),
                limits::sign_ups,
            )),
        )
        .route(
            "/api/v1/auth/sign-in",
            post(accounts::sign_in).layer(axum::middleware::from_fn_with_state(
                state.clone(),
                limits::sign_ins,
            )),
        )
        .route(
            "/api/v1/visit",
            post(numbers::visit).layer(axum::middleware::from_fn_with_state(
                state.clone(),
                limits::visits,
            )),
        )
        .route("/api/v1/auth/sign-out", post(accounts::sign_out))
        .route(
            "/api/v1/auth/sign-out-everywhere",
            post(accounts::sign_out_everywhere),
        )
        .route(
            "/api/v1/me",
            get(accounts::me).delete(accounts::delete_account),
        )
        .route("/api/v1/profile", get(profile::show))
        .route("/api/v1/profile/answers/{step}", put(profile::answer))
        .route("/api/v1/profile/pay-bands", get(profile::pay_bands))
        .route(
            "/api/v1/profile/cv",
            get(cv::show)
                .put(axum::handler::Handler::layer(
                    cv::upload,
                    axum::middleware::from_fn_with_state(state.clone(), limits::uploads),
                ))
                .layer(axum::extract::DefaultBodyLimit::max(cv::BODY_LIMIT)),
        )
        .route(
            "/api/v1/profile/cv/text",
            post(cv::paste).layer(axum::middleware::from_fn_with_state(
                state.clone(),
                limits::uploads,
            )),
        )
        .route("/api/v1/profile/preview", get(matching::preview))
        .route("/api/v1/matches", get(matching::show))
        .route("/api/v1/matches/refresh", post(matching::refresh))
        .route("/api/v1/matches/{id}/mark", put(matching::mark))
        .route("/api/v1/cv", get(own_cv::show).put(own_cv::save))
        .route("/api/v1/employer", get(employers::overview))
        .route(
            "/api/v1/employer/companies",
            post(employers::create_company),
        )
        .route(
            "/api/v1/employer/companies/{id}",
            put(employers::update_company),
        )
        .route(
            "/api/v1/employer/companies/{id}/postings",
            post(employers::create_posting),
        )
        .route(
            "/api/v1/employer/postings/{id}",
            get(employers::show_posting).put(employers::update_posting),
        )
        .route(
            "/api/v1/employer/postings/{id}/status",
            post(employers::set_status),
        )
        .route(
            "/api/v1/employer/postings/{id}/duplicate",
            post(employers::duplicate),
        )
        .route(
            "/api/v1/employer/postings/{id}/reach",
            get(employers::reach),
        )
        .route(
            "/api/v1/employer/companies/{id}/people",
            get(invites::people),
        )
        .route(
            "/api/v1/employer/companies/{id}/invites",
            post(invites::invite),
        )
        .route("/api/v1/employer/invites/{id}", delete(invites::withdraw))
        .route(
            "/api/v1/employer/join/{token}",
            get(invites::joining).post(invites::join),
        )
        .route("/api/v1/jobs/{id}", get(employers::public_job))
        .route("/api/v1/jobs/{id}/report", post(reports::report))
        .route("/api/v1/applications", get(applications::list))
        .route("/api/v1/applications/{id}", put(applications::set_stage))
        .route("/api/v1/matches/{id}/prepare", post(tailoring::prepare))
        .route("/api/v1/today", get(today::today))
        .route("/api/v1/matches/{id}/prepared", get(tailoring::prepared))
        .route(
            "/api/v1/matches/{id}/prepared/lines/{n}",
            put(tailoring::edit_line),
        )
        .route(
            "/api/v1/matches/{id}/prepared/approve",
            post(tailoring::approve),
        )
        .route("/api/v1/matches/{id}/prepared/sent", post(tailoring::sent))
        .route("/api/v1/me/email", put(reminders::choice))
        .route(
            "/api/v1/emails/stop/{token}",
            get(reminders::stop_state).post(reminders::stop),
        )
        .route("/api/v1/me/export", get(data_rights::export))
        .route("/api/v1/reference/roles", get(reference::roles))
        .route("/api/v1/reference/cities", get(reference::cities))
        .route("/api", any(api_not_found))
        .route("/api/", any(api_not_found))
        .route("/api/{*rest}", any(api_not_found))
        .with_state(state)
}

async fn api_not_found() -> ApiError {
    ApiError::not_found()
}

/// What wraps every route: a panic becomes a 500, `origin::check` refuses a state-changing
/// request from another site before routing, and `request::handle` (outermost) gives the
/// request its ID, its log line, the error shape and the security headers.
fn with_middleware(router: Router) -> Router {
    router
        .layer(CatchPanicLayer::custom(panicked))
        .layer(axum::middleware::from_fn(origin::check))
        .layer(axum::middleware::from_fn(request::handle))
}

/// The panic message is not logged, here or by the panic hook (`logging::init`): it can quote
/// the data the handler was working on. This line ties the panic to its request.
fn panicked(_: Box<dyn Any + Send + 'static>) -> Response {
    tracing::error!("a request handler panicked");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

/// Runs the binary in the mode named on the command line.
pub async fn run(mode: Option<&str>) -> Result<(), String> {
    match mode {
        Some("web") => {
            let config = Config::from_env().map_err(|error| error.to_string())?;
            serve(&config).await
        }
        Some("migrate") => {
            let url = Config::database_url_from_env().map_err(|error| error.to_string())?;
            let applied = db::migrate(&db::pool(&url)?).await?;
            println!("app: {applied} migrations applied");
            Ok(())
        }
        Some("companies") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            companies::cli(&args).await
        }
        Some("reports") => reports::cli().await,
        Some("numbers") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            numbers::cli(&args).await
        }
        Some("worker") => {
            let config = config::WorkerConfig::from_env().map_err(|error| error.to_string())?;
            worker::work(&config).await
        }
        Some(other) => Err(format!(
            "unknown mode '{other}': use web, worker, migrate, companies, reports or numbers"
        )),
        None => Err("usage: app <web|worker|migrate|companies|reports|numbers>".into()),
    }
}

async fn serve(config: &Config) -> Result<(), String> {
    let pool = db::sized_pool(&config.database_url, config.pool_size())?;
    let mut state = AppState::with_gateway(pool.clone(), worker::gateway(pool, &config.models));
    state.extractor = std::env::current_exe().ok();
    state.matches_fresh = Duration::from_secs(config.matches_fresh_seconds);
    let proxies = limits::trusted(&config.trusted_proxies)?;
    state.limits = std::sync::Arc::new(limits::Limits::new(
        config.sign_ups_per_address_hour,
        config.uploads_per_address_hour,
        proxies.clone(),
    ));
    let listener = tokio::net::TcpListener::bind(config.bind)
        .await
        .map_err(|error| format!("cannot listen on {}: {error}", config.bind))?;
    let stop = stop_signal().map_err(|error| format!("cannot wait for a stop signal: {error}"))?;
    logging::init();
    tracing::info!(bind = %config.bind, "listening");
    let every = Duration::from_secs(config.flags_refresh_seconds.get());
    let refresh = state.flags.clone().refresh_every(state.pool.clone(), every);
    // Counted per address and closed when idle (`connections`).
    let listener = connections::Guarded::new(listener, proxies, |peer| Some(peer.ip()));
    let served = serve_until(listener, router(&config.static_dir, state), stop).await;
    refresh.abort();
    served
}

/// A future that resolves when the process is told to stop: SIGTERM (a balancer draining the
/// instance, `docker stop`) or SIGINT (Ctrl-C). The handlers are installed by this call, not
/// when the future is first polled, so a signal that arrives early is not lost.
pub fn stop_signal() -> std::io::Result<impl Future<Output = ()> + Send + 'static> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
    })
}

/// Serves until `stop` resolves, then takes no new connections, lets the requests already
/// being read or answered finish, and returns (spec 7.10: the balancer drains an instance
/// before it is replaced).
async fn serve_until<L>(
    listener: L,
    app: Router,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), String>
where
    L: Listener,
    L::Addr: std::fmt::Debug + Clone + Send + Sync + 'static,
{
    let stop = async move {
        stop.await;
        tracing::info!("stopping: open requests finish, no new ones are taken");
    };
    // Each request knows the address of the connection it came on (`limits`).
    // `tap_io` lets any listener hand its peer's address to the request.
    axum::serve(
        listener.tap_io(|_| {}),
        app.into_make_service_with_connect_info::<L::Addr>(),
    )
    .with_graceful_shutdown(stop)
    .await
    .map_err(|error| error.to_string())?;
    tracing::info!("stopped");
    Ok(())
}

#[cfg(test)]
mod test_support {
    use std::path::PathBuf;

    use crate::AppState;
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use axum::response::Response;
    use tower::ServiceExt;

    pub async fn send(app: Router, request: Request<Body>) -> Response {
        app.oneshot(request).await.expect("the router cannot fail")
    }

    pub async fn get(app: Router, path: &str) -> Response {
        send(app, Request::get(path).body(Body::empty()).unwrap()).await
    }

    pub async fn body_text(response: Response) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    pub async fn body_json(response: Response) -> serde_json::Value {
        serde_json::from_str(&body_text(response).await).expect("a JSON body")
    }

    /// One signed-in request as a browser on this origin would send it, through the whole
    /// router: the status and the JSON body (null for an answer with none, such as 204). The
    /// helper every route's tests share.
    pub async fn call(
        state: &AppState,
        cookie: &str,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> (u16, serde_json::Value) {
        use axum::http::header;
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, cookie)
            .header(header::ORIGIN, "http://localhost")
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let response = send(
            crate::with_middleware(crate::routes(state.clone())),
            request,
        )
        .await;
        let status = response.status().as_u16();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body = if bytes.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::from_slice(&bytes).expect("a JSON body")
        };
        (status, body)
    }

    /// A state whose database is a port nobody listens on. No connection is tried until a
    /// handler asks for one, so it serves every test that is not about the database.
    pub fn no_database() -> AppState {
        let url = "postgres://nobody:seeded-pass@127.0.0.1:1/none";
        AppState::new(crate::db::pool(&url.into()).unwrap())
    }

    /// A fresh directory that looks like a built front end, with a file beside it that must
    /// never be served.
    pub fn static_dir(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("http-test-{}-{name}", std::process::id()));
        let dir = root.join("dist");
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(
            dir.join("index.html"),
            "<!doctype html><title>front end</title>",
        )
        .unwrap();
        std::fs::write(dir.join("assets/app.js"), "console.log('asset')").unwrap();
        std::fs::write(
            root.join("outside.txt"),
            "seeded file outside the directory",
        )
        .unwrap();
        dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logging::tests::capture;
    use crate::test_support::{body_text, get, no_database, static_dir};
    use axum::http::header;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
    use tokio::sync::{mpsc, oneshot};
    use tokio::time::timeout;

    #[tokio::test]
    async fn static_files_are_served_from_the_directory() {
        let app = router(&static_dir("served"), no_database());
        let response = get(app.clone(), "/assets/app.js").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "text/javascript");
        assert_eq!(body_text(response).await, "console.log('asset')");

        let response = get(app, "/").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(body_text(response).await.contains("front end"));
    }

    #[tokio::test]
    async fn static_files_a_compressed_copy_is_sent_to_a_browser_that_accepts_it() {
        let dir = static_dir("compressed");
        // The build's copies; their bytes need not be real Brotli for this test.
        std::fs::write(dir.join("assets/app.js.br"), "brotli copy").unwrap();
        std::fs::write(dir.join("assets/app.js.gz"), "gzip copy").unwrap();
        std::fs::write(dir.join("index.html.br"), "brotli page").unwrap();
        let app = router(&dir, no_database());
        let ask = |path: &str, accepts: Option<&str>| {
            use crate::test_support::send;
            use axum::body::Body;
            let mut request = axum::http::Request::get(path);
            if let Some(accepts) = accepts {
                request = request.header(header::ACCEPT_ENCODING, accepts);
            }
            send(app.clone(), request.body(Body::empty()).unwrap())
        };
        for (accepts, encoding, body) in [
            (Some("gzip, deflate, br"), Some("br"), "brotli copy"),
            (Some("gzip"), Some("gzip"), "gzip copy"),
            (None, None, "console.log('asset')"),
        ] {
            let response = ask("/assets/app.js", accepts).await;
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                response
                    .headers()
                    .get(header::CONTENT_ENCODING)
                    .map(|value| value.to_str().unwrap()),
                encoding
            );
            // The same kind of file, kept as long, and caches told the answer depends on it.
            assert_eq!(response.headers()[header::CONTENT_TYPE], "text/javascript");
            assert_eq!(response.headers()[header::CACHE_CONTROL], cache::IMMUTABLE);
            if encoding.is_some() {
                assert!(
                    response.headers()[header::VARY]
                        .to_str()
                        .unwrap()
                        .to_lowercase()
                        .contains("accept-encoding")
                );
            }
            assert_eq!(body_text(response).await, body);
        }
        // The page itself, also when reached by a path only the browser knows.
        for path in ["/", "/applications"] {
            let response = ask(path, Some("br")).await;
            assert_eq!(response.headers()[header::CONTENT_ENCODING], "br");
            assert_eq!(body_text(response).await, "brotli page");
        }
    }

    #[tokio::test]
    async fn static_files_unknown_path_answers_with_index_html() {
        let app = router(&static_dir("fallback"), no_database());
        for path in ["/onboarding/3", "/apiary"] {
            let response = get(app.clone(), path).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert!(body_text(response).await.contains("front end"), "{path}");
        }
    }

    #[tokio::test]
    async fn static_files_never_answer_under_api_or_for_the_server_routes() {
        let app = router(&static_dir("api"), no_database());
        for path in ["/api", "/api/", "/api/v1/nothing", "/api/index.html"] {
            let response = get(app.clone(), path).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
            assert!(!body_text(response).await.contains("front end"), "{path}");
        }
        let response = get(app, "/healthz").await;
        assert!(body_text(response).await.contains("ok"));
    }

    #[tokio::test]
    async fn static_files_outside_the_directory_are_not_served() {
        let app = router(&static_dir("outside"), no_database());
        for path in [
            "/../outside.txt",
            "/..%2Foutside.txt",
            "/assets/../../outside.txt",
        ] {
            let response = get(app.clone(), path).await;
            assert!(!body_text(response).await.contains("seeded"), "{path}");
        }
    }

    #[tokio::test]
    async fn run_refuses_a_missing_or_unknown_mode_and_a_worker_without_a_database() {
        assert!(run(None).await.unwrap_err().contains("usage"));
        assert!(run(Some("serve")).await.unwrap_err().contains("'serve'"));
        // The worker's own start-up is the script test's (`scripts/tests/app.sh`): here a
        // database in the environment would start it for good. Its configuration:
        let missing = config::WorkerConfig::load(figment::providers::Env::prefixed("APP_NOT_SET_"));
        assert!(missing.unwrap_err().to_string().contains("database_url"));
    }

    #[tokio::test]
    async fn serve_reports_an_address_it_cannot_listen_on() {
        // 192.0.2.1 is reserved for documentation (RFC 5737): no machine has it.
        let config = Config {
            bind: "192.0.2.1:8080".parse().unwrap(),
            static_dir: static_dir("serve"),
            database_url: "postgres://nobody:seeded-pass@127.0.0.1:1/none".into(),
            flags_refresh_seconds: std::num::NonZeroU64::MIN,
            database_max_connections: std::num::NonZeroU32::new(20).unwrap(),
            database_wait_seconds: std::num::NonZeroU64::new(5).unwrap(),
            matches_fresh_seconds: 300,
            sign_ups_per_address_hour: 10,
            uploads_per_address_hour: 30,
            trusted_proxies: String::new(),
            models: crate::config::Models {
                anthropic_api_key: Some("sk-test".to_owned().into()),
                anthropic_base_url: "https://api.anthropic.com".into(),
                model_route2_url: None,
                model_route2_key: None,
                model_route2_prefix: String::new(),
                ai_user_daily_usd: 0.5,
                ai_product_monthly_usd: 50.0,
            },
        };
        let error = serve(&config).await.unwrap_err();
        assert!(error.contains("cannot listen on 192.0.2.1:8080"), "{error}");
    }

    /// Connections handed over in memory: the tests must not need a port.
    struct Wires(mpsc::UnboundedReceiver<DuplexStream>);

    impl Listener for Wires {
        type Io = DuplexStream;
        type Addr = &'static str;

        async fn accept(&mut self) -> (DuplexStream, &'static str) {
            match self.0.recv().await {
                Some(io) => (io, "memory"),
                None => std::future::pending().await,
            }
        }

        fn local_addr(&self) -> std::io::Result<&'static str> {
            Ok("memory")
        }
    }

    /// `serve_until` running on in-memory connections, with the means to stop it.
    struct Server {
        wires: mpsc::UnboundedSender<DuplexStream>,
        stop: oneshot::Sender<()>,
        done: tokio::task::JoinHandle<Result<(), String>>,
    }

    impl Server {
        fn start(name: &str) -> Self {
            let (wires, listener) = mpsc::unbounded_channel();
            let (stop, stopped) = oneshot::channel::<()>();
            let app = router(&static_dir(name), no_database());
            let done = tokio::spawn(serve_until(Wires(listener), app, async {
                let _ = stopped.await;
            }));
            Self { wires, stop, done }
        }

        fn connect(&self) -> DuplexStream {
            let (client, server) = tokio::io::duplex(4096);
            self.wires.send(server).expect("the server is running");
            client
        }
    }

    const WAIT: Duration = Duration::from_secs(5);

    /// Reads until `text` has arrived, and fails if the connection ends or stalls first.
    async fn read_until(client: &mut DuplexStream, text: &str) -> String {
        let mut seen = String::new();
        let mut buffer = [0; 1024];
        while !seen.contains(text) {
            let count = timeout(WAIT, client.read(&mut buffer))
                .await
                .expect("the server answers in time")
                .unwrap();
            assert_ne!(count, 0, "the connection ended after: {seen}");
            seen.push_str(std::str::from_utf8(&buffer[..count]).unwrap());
        }
        seen
    }

    /// Everything still to come on the connection, up to its end.
    async fn read_to_end(client: &mut DuplexStream) -> String {
        let mut rest = String::new();
        timeout(WAIT, client.read_to_string(&mut rest))
            .await
            .expect("the server closes the connection in time")
            .unwrap();
        rest
    }

    #[tokio::test]
    async fn serve_until_answers_then_stops_and_closes_an_idle_connection() {
        let (log, _guard) = capture();
        let server = Server::start("serve-until-idle");
        let mut client = server.connect();
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nhost: test\r\n\r\n")
            .await
            .unwrap();
        let answer = read_until(&mut client, r#"{"status":"ok"}"#).await;
        assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");

        // The connection is kept alive and the server keeps running until it is told to stop.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!server.done.is_finished());
        assert!(!log.text().contains("stop"), "{}", log.text());

        server.stop.send(()).unwrap();
        let result = timeout(WAIT, server.done)
            .await
            .expect("the server returns once it is told to stop");
        assert_eq!(result.unwrap(), Ok(()));
        assert_eq!(read_to_end(&mut client).await, "");

        let messages: Vec<String> = log
            .lines()
            .iter()
            .filter_map(|line| line["fields"]["message"].as_str().map(str::to_owned))
            .collect();
        assert_eq!(
            messages,
            [
                "request finished",
                "stopping: open requests finish, no new ones are taken",
                "stopped"
            ]
        );
    }

    #[tokio::test]
    async fn serve_until_answers_a_request_that_began_before_the_stop() {
        let server = Server::start("serve-until-open");
        let mut client = server.connect();
        client
            .write_all(b"GET /healthz HTTP/1.1\r\n")
            .await
            .unwrap();
        // Let the server read those bytes, then tell it to stop, and let it act on that.
        tokio::time::sleep(Duration::from_millis(100)).await;
        server.stop.send(()).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!server.done.is_finished(), "stopped with a request open");

        client.write_all(b"host: test\r\n\r\n").await.unwrap();
        let answer = read_to_end(&mut client).await;
        assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
        assert!(answer.ends_with(r#"{"status":"ok"}"#), "{answer}");

        let result = timeout(WAIT, server.done)
            .await
            .expect("the server returns when the open request is answered");
        assert_eq!(result.unwrap(), Ok(()));
    }
}

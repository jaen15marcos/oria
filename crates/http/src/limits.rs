//! A limit on sign-ups and CV uploads from one network address (roadmap step 43; D-18), in
//! the product itself, so that it does not depend on a balancer being set up for it.
//!
//! The address is the connection's own when the server is reached directly. Behind a balancer
//! named in `APP_TRUSTED_PROXIES`, it is the last address in `X-Forwarded-For` that is not
//! one of those proxies: everything to its left was written by the caller and may be made up.
//! When the address cannot be told (a private network address that is not a trusted proxy, as
//! behind a balancer nobody named, or a local run), there is no limit: limiting the
//! balancer's own address would stop every sign-up at once. That case is logged once.
//!
//! Counts are kept in memory, per server: with two servers an address gets the limit at each.
//! An IPv6 address is counted by its /64, the block one connection is usually given. At most
//! 100,000 addresses are remembered; when that many are in the hour (a flood from very many
//! networks), the ones whose hour is over are dropped at most once a minute, and a new address
//! is let through uncounted with an alert, so that such a flood cannot shut every newcomer out.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use axum::extract::connect_info::MockConnectInfo;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::AppState;
use crate::error::ApiError;

/// How long an attempt counts against its address.
const WINDOW: Duration = Duration::from_secs(60 * 60);
/// Addresses remembered at most.
const MOST_ADDRESSES: usize = 100_000;
/// How often, at most, a full list is looked through for addresses whose hour is over.
const SWEEP: Duration = Duration::from_secs(60);

/// Sign-in attempts one address may make in an hour. A session lasts 30 days, so even an
/// office behind one address signs in rarely; an attacker trying passwords needs thousands.
const SIGN_INS: usize = 30;

/// Visits one address may add to the owner's count in an hour: one a tab, a few tabs.
const VISITS: usize = 20;

/// What is limited, each with its own count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    SignUp,
    Upload,
    /// Sign-in attempts, right or wrong: five wrong ones lock one address's account
    /// (`accounts`), and this slows someone trying one password on many accounts.
    SignIn,
    /// Visits counted for the owner's funnel (`numbers`): a script cannot inflate them.
    Visit,
}

/// A network: an address and how many of its leading bits must match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Net {
    base: IpAddr,
    prefix: u8,
}

impl Net {
    /// `10.0.0.5`, `10.0.0.0/8` or `fd00::/8`; `None` for anything else.
    pub fn parse(text: &str) -> Option<Net> {
        let (address, prefix) = match text.trim().split_once('/') {
            Some((address, prefix)) => (address, Some(prefix)),
            None => (text.trim(), None),
        };
        let base = address.parse::<IpAddr>().ok()?.to_canonical();
        let most = if base.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix {
            Some(prefix) => prefix.parse::<u8>().ok().filter(|bits| *bits <= most)?,
            None => most,
        };
        Some(Net { base, prefix })
    }

    fn contains(&self, address: IpAddr) -> bool {
        match (self.base, address.to_canonical()) {
            (IpAddr::V4(net), IpAddr::V4(address)) => {
                let mask = u32::MAX
                    .checked_shl(32 - u32::from(self.prefix))
                    .unwrap_or(0);
                u32::from(net) & mask == u32::from(address) & mask
            }
            (IpAddr::V6(net), IpAddr::V6(address)) => {
                let mask = u128::MAX
                    .checked_shl(128 - u32::from(self.prefix))
                    .unwrap_or(0);
                u128::from(net) & mask == u128::from(address) & mask
            }
            _ => false,
        }
    }
}

/// Reads `APP_TRUSTED_PROXIES`: addresses or networks separated by commas; empty is none.
pub fn trusted(text: &str) -> Result<Vec<Net>, String> {
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            Net::parse(part).ok_or_else(|| {
                format!("APP_TRUSTED_PROXIES: '{part}' is not an address or a network")
            })
        })
        .collect()
}

/// An address on a private, shared, loopback or link-local network: one that many people can
/// stand behind.
fn private(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(v4) => {
            let shared = Net::parse("100.64.0.0/10").is_some_and(|net| net.contains(address));
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || shared
        }
        IpAddr::V6(v6) => {
            let local = (v6.segments()[0] & 0xfe00) == 0xfc00;
            let link = (v6.segments()[0] & 0xffc0) == 0xfe80;
            v6.is_loopback() || v6.is_unspecified() || local || link
        }
    }
}

/// An address that stands for many callers and is never counted as one: a trusted proxy, or a
/// private address nobody named.
pub fn uncounted(address: IpAddr, proxies: &[Net]) -> bool {
    private(address) || proxies.iter().any(|net| net.contains(address))
}

/// The caller's address, or `None` when it cannot be told apart from other callers'.
pub fn client(peer: IpAddr, forwarded: Option<&str>, proxies: &[Net]) -> Option<IpAddr> {
    let trusted = |address: IpAddr| proxies.iter().any(|net| net.contains(address));
    if trusted(peer) {
        // The nearest hop that is not one of ours: what it says is the only part we can trust.
        return forwarded?
            .split(',')
            .rev()
            .map(|hop| hop.trim().parse::<IpAddr>().ok())
            .take_while(Option::is_some)
            .flatten()
            .map(|hop| hop.to_canonical())
            .find(|hop| !trusted(*hop))
            // A private hop nobody named (a proxy inside the network) stands for many callers.
            .filter(|hop| !private(*hop));
    }
    (!private(peer)).then(|| peer.to_canonical())
}

/// What a count is kept under: the address, or for IPv6 its /64.
fn bucket(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6((u128::from(v6) & !u128::from(u64::MAX)).into()),
        v4 => v4,
    }
}

type Seen = HashMap<(Action, IpAddr), VecDeque<Instant>>;

/// The attempts of each address in the last hour, and the most each action allows.
pub struct Limits {
    most: HashMap<Action, usize>,
    proxies: Vec<Net>,
    /// The counts, and when the full list was last looked through.
    seen: Mutex<(Seen, Option<Instant>)>,
    room: usize,
    warned: AtomicBool,
}

impl Default for Limits {
    /// Ten sign-ups, thirty CV uploads and thirty sign-ins an hour from one address; no
    /// trusted proxy.
    fn default() -> Self {
        Limits::new(10, 30, Vec::new())
    }
}

impl Limits {
    /// A limit of 0 is none.
    pub fn new(sign_ups: usize, uploads: usize, proxies: Vec<Net>) -> Self {
        Limits {
            most: HashMap::from([
                (Action::SignUp, sign_ups),
                (Action::Upload, uploads),
                (Action::SignIn, SIGN_INS),
                (Action::Visit, VISITS),
            ]),
            proxies,
            seen: Mutex::default(),
            room: MOST_ADDRESSES,
            warned: AtomicBool::new(false),
        }
    }

    /// The same limits, with another number of sign-ins an hour.
    #[cfg(test)]
    fn with_sign_ins(mut self, most: usize) -> Self {
        self.most.insert(Action::SignIn, most);
        self
    }

    /// The same limits, remembering at most `addresses` addresses.
    #[cfg(test)]
    fn with_room(mut self, addresses: usize) -> Self {
        self.room = addresses;
        self
    }

    /// Counts an attempt at `now`; when the address has had its share, `Err` with how long
    /// until its oldest attempt leaves the window.
    fn attempt(&self, action: Action, address: IpAddr, now: Instant) -> Result<(), Duration> {
        let most = self.most.get(&action).copied().unwrap_or(0);
        if most == 0 {
            return Ok(());
        }
        let address = bucket(address);
        let mut guard = self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (seen, swept) = &mut *guard;
        let key = (action, address);
        if seen.len() >= self.room && !seen.contains_key(&key) {
            // Full: drop the addresses whose hour is over, but look through at most once a minute.
            let sweep = swept.is_none_or(|last| now.duration_since(last) >= SWEEP);
            if sweep {
                seen.retain(|_, times| {
                    times
                        .back()
                        .is_some_and(|last| now.duration_since(*last) < WINDOW)
                });
                *swept = Some(now);
            }
            if seen.len() >= self.room {
                // Still full: let the newcomer through uncounted rather than refuse everyone
                // new; say so at most once a minute.
                if sweep {
                    tracing::warn!(
                        alert = true,
                        "the per-address limit is full of addresses from the last hour: new ones pass uncounted"
                    );
                }
                return Ok(());
            }
        }
        let times = seen.entry(key).or_default();
        while times
            .front()
            .is_some_and(|first| now.duration_since(*first) >= WINDOW)
        {
            times.pop_front();
        }
        if times.len() >= most {
            let oldest = times.front().copied().unwrap_or(now);
            return Err(WINDOW.saturating_sub(now.duration_since(oldest)));
        }
        times.push_back(now);
        Ok(())
    }
}

async fn limited(state: &AppState, action: Action, request: Request, next: Next) -> Response {
    // The connection's address; as axum's own extractor does, a test may stand one in.
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(address)| address.ip())
        .or_else(|| {
            request
                .extensions()
                .get::<MockConnectInfo<SocketAddr>>()
                .map(|MockConnectInfo(address)| address.ip())
        });
    let forwarded = request
        .headers()
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok());
    let limits = &state.limits;
    let address = peer.and_then(|peer| {
        let found = client(peer, forwarded, &limits.proxies);
        if found.is_none() && forwarded.is_some() && !limits.warned.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                alert = true,
                "requests come through a proxy that is not trusted, so sign-ups and uploads are not limited by address: set APP_TRUSTED_PROXIES"
            );
        }
        found
    });
    if let Some(address) = address
        && let Err(wait) = limits.attempt(action, address, Instant::now())
    {
        tracing::warn!(?action, "an address passed its hourly limit: answered 429");
        let mut response = ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_tries",
            "Too many tries from your network in the last hour. Try again later.",
        )
        .into_response();
        if let Ok(seconds) = HeaderValue::from_str(&wait.as_secs().max(1).to_string()) {
            response.headers_mut().insert(header::RETRY_AFTER, seconds);
        }
        return response;
    }
    next.run(request).await
}

/// The limit on sign-ups, as a layer of the sign-up route.
pub async fn sign_ups(State(state): State<AppState>, request: Request, next: Next) -> Response {
    limited(&state, Action::SignUp, request, next).await
}

/// The limit on sign-in attempts, as a layer of the sign-in route.
pub async fn sign_ins(State(state): State<AppState>, request: Request, next: Next) -> Response {
    limited(&state, Action::SignIn, request, next).await
}

/// The limit on counted visits, as a layer of that route.
pub async fn visits(State(state): State<AppState>, request: Request, next: Next) -> Response {
    limited(&state, Action::Visit, request, next).await
}

/// The limit on CV uploads (a file or pasted text), as a layer of those routes.
pub async fn uploads(State(state): State<AppState>, request: Request, next: Next) -> Response {
    limited(&state, Action::Upload, request, next).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn the_address_is_the_callers_own_or_what_a_trusted_proxy_says_and_otherwise_unknown() {
        let none: Vec<Net> = Vec::new();
        // Reached directly: the connection's own address; what the caller writes is ignored.
        assert_eq!(
            client(ip("203.0.113.7"), None, &none),
            Some(ip("203.0.113.7"))
        );
        assert_eq!(
            client(ip("203.0.113.7"), Some("198.51.100.1"), &none),
            Some(ip("203.0.113.7"))
        );
        // A private or local address nobody named: many callers stand behind it.
        for peer in [
            "10.0.0.5",
            "192.168.1.2",
            "172.20.0.1",
            "127.0.0.1",
            "100.64.3.4",
            "::1",
            "fd12::1",
            "fe80::1",
        ] {
            assert_eq!(client(ip(peer), Some("203.0.113.7"), &none), None, "{peer}");
        }
        // Behind a trusted balancer: the nearest address it was not, never one the caller wrote.
        let ours = trusted("10.0.0.0/8, 192.0.2.10").unwrap();
        assert_eq!(
            client(ip("10.0.0.5"), Some("203.0.113.7"), &ours),
            Some(ip("203.0.113.7"))
        );
        assert_eq!(
            client(
                ip("10.0.0.5"),
                Some("6.6.6.6, 203.0.113.7, 192.0.2.10"),
                &ours
            ),
            Some(ip("203.0.113.7"))
        );
        assert_eq!(client(ip("10.0.0.5"), None, &ours), None);
        assert_eq!(client(ip("10.0.0.5"), Some("10.1.1.1"), &ours), None);
        // A hop that is not an address stops the walk: what lies left of it is not believed.
        assert_eq!(
            client(ip("10.0.0.5"), Some("203.0.113.7, unknown"), &ours),
            None
        );
        // A private hop nobody named, behind the named balancer: many callers, so unknown.
        let named = trusted("192.0.2.10").unwrap();
        assert_eq!(
            client(ip("192.0.2.10"), Some("203.0.113.9, 10.1.2.3"), &named),
            None
        );
        // IPv6, and an IPv4 address written as IPv6.
        let six = trusted("2001:db8::/32").unwrap();
        assert_eq!(
            client(ip("2001:db8::1"), Some("2001:4860::8888"), &six),
            Some(ip("2001:4860::8888"))
        );
        assert_eq!(
            client(ip("::ffff:203.0.113.7"), None, &none),
            Some(ip("203.0.113.7"))
        );
    }

    #[test]
    fn trusted_proxies_are_addresses_or_networks_and_anything_else_is_refused() {
        assert_eq!(trusted("").unwrap(), Vec::new());
        assert_eq!(trusted(" 10.0.0.0/8 ,fd00::/8").unwrap().len(), 2);
        for bad in ["10.0.0.0/33", "balancer", "10.0.0.0/x", "::/129", "10.0.0"] {
            assert!(trusted(bad).is_err(), "{bad}");
        }
        assert!(Net::parse("0.0.0.0/0").unwrap().contains(ip("8.8.8.8")));
        assert!(!Net::parse("10.0.0.0/8").unwrap().contains(ip("11.0.0.1")));
        assert!(!Net::parse("10.0.0.0/8").unwrap().contains(ip("::1")));
    }

    #[test]
    fn a_full_list_lets_newcomers_through_uncounted_until_an_hour_frees_room() {
        let limits = Limits::new(10, 10, Vec::new()).with_room(3);
        let start = Instant::now();
        for n in 1..=3 {
            let address = ip(&format!("203.0.113.{n}"));
            assert_eq!(limits.attempt(Action::SignUp, address, start), Ok(()));
        }
        // Full of addresses still in their hour: a new one passes, uncounted (a flood from many
        // networks must not shut every newcomer out); a known one is still counted.
        for _ in 0..20 {
            assert_eq!(
                limits.attempt(Action::SignUp, ip("203.0.113.4"), start),
                Ok(())
            );
        }
        assert_eq!(limits.seen.lock().unwrap().0.len(), 3);
        assert_eq!(
            limits.attempt(Action::SignUp, ip("203.0.113.1"), start),
            Ok(())
        );
        // An hour on, the list is looked through once and there is room again.
        let later = start + WINDOW + SWEEP;
        assert_eq!(
            limits.attempt(Action::SignUp, ip("203.0.113.4"), later),
            Ok(())
        );
        assert_eq!(limits.seen.lock().unwrap().0.len(), 1);
    }

    #[test]
    fn an_address_has_its_share_an_hour_and_each_action_its_own() {
        let limits = Limits::new(10, 2, Vec::new());
        let (one, other) = (ip("203.0.113.7"), ip("198.51.100.1"));
        let start = Instant::now();
        for _ in 0..10 {
            assert_eq!(limits.attempt(Action::SignUp, one, start), Ok(()));
        }
        let wait = limits
            .attempt(Action::SignUp, one, start + Duration::from_secs(60))
            .unwrap_err();
        assert_eq!(wait, WINDOW - Duration::from_secs(60));
        // Another address, and another action, have their own counts.
        assert_eq!(limits.attempt(Action::SignUp, other, start), Ok(()));
        assert_eq!(limits.attempt(Action::Upload, one, start), Ok(()));
        // An hour after the first, there is room again.
        assert_eq!(limits.attempt(Action::SignUp, one, start + WINDOW), Ok(()));
        // One IPv6 connection's /64 is one address, however many addresses it uses.
        let six = Limits::new(2, 2, Vec::new());
        for n in 1..=2 {
            let address = ip(&format!("2001:db8:1:2::{n}"));
            assert_eq!(six.attempt(Action::SignUp, address, start), Ok(()));
        }
        assert!(
            six.attempt(Action::SignUp, ip("2001:db8:1:2::99"), start)
                .is_err()
        );
        assert_eq!(
            six.attempt(Action::SignUp, ip("2001:db8:1:3::1"), start),
            Ok(())
        );
        // A limit of 0 is none.
        let off = Limits::new(0, 0, Vec::new());
        for _ in 0..100 {
            assert_eq!(off.attempt(Action::SignUp, one, start), Ok(()));
        }
    }

    mod through_the_router {
        use std::sync::Arc;

        use axum::Router;
        use axum::body::Body;
        use axum::http::{Request, header};
        use serde_json::json;

        use super::*;
        use crate::db::tests::TestDb;
        use crate::test_support::{body_json, send};

        fn from(state: &AppState, address: [u8; 4]) -> Router {
            crate::with_middleware(crate::routes(state.clone()))
                .layer(MockConnectInfo(SocketAddr::from((address, 40_000))))
        }

        fn sign_up(email: &str) -> Request<Body> {
            Request::post("/api/v1/auth/sign-up")
                .header(header::ORIGIN, "http://localhost")
                .header(header::HOST, "localhost")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "email": email, "password": "a long enough password", "age_confirmed": true })
                        .to_string(),
                ))
                .unwrap()
        }

        #[tokio::test]
        async fn the_eleventh_sign_up_from_one_address_in_an_hour_is_answered_429() {
            let db = TestDb::migrated().await;
            let mut state = AppState::new(db.pool.clone());
            state.limits = Arc::new(Limits::new(10, 2, Vec::new()));
            let caller = [203, 0, 113, 7];
            for n in 0..10 {
                let response =
                    send(from(&state, caller), sign_up(&format!("p{n}@example.ca"))).await;
                assert_eq!(response.status(), 201, "sign-up {n}");
            }
            let response = send(from(&state, caller), sign_up("p10@example.ca")).await;
            assert_eq!(response.status(), 429);
            let wait: u64 = response.headers()[header::RETRY_AFTER]
                .to_str()
                .unwrap()
                .parse()
                .unwrap();
            assert!((3_500..=3_600).contains(&wait), "{wait}");
            assert_eq!(body_json(response).await["error"]["code"], "too_many_tries");
            // Nothing was made for the refused one; another address is not held back.
            let made: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
                .fetch_one(&db.admin)
                .await
                .unwrap();
            assert_eq!(made, 10);
            let other = send(from(&state, [198, 51, 100, 1]), sign_up("p10@example.ca")).await;
            assert_eq!(other.status(), 201);

            // Uploads have their own count: the third pasted CV from one address is refused
            // before it is read.
            let cookie = other.headers()[header::SET_COOKIE]
                .to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned();
            let paste = || {
                Request::post("/api/v1/profile/cv/text")
                    .header(header::COOKIE, &cookie)
                    .header(header::ORIGIN, "http://localhost")
                    .header(header::HOST, "localhost")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({ "text": "Ada Lovelace, Data Analyst" }).to_string(),
                    ))
                    .unwrap()
            };
            for _ in 0..2 {
                let response = send(from(&state, caller), paste()).await;
                assert_ne!(response.status(), 429);
            }
            assert_eq!(send(from(&state, caller), paste()).await.status(), 429);

            // Sign-ins, right or wrong, have a count of their own: one password tried on many
            // accounts from one address is stopped.
            state.limits = Arc::new(Limits::new(10, 2, Vec::new()).with_sign_ins(3));
            let sign_in = |email: &str| {
                Request::post("/api/v1/auth/sign-in")
                    .header(header::ORIGIN, "http://localhost")
                    .header(header::HOST, "localhost")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({ "email": email, "password": "Winter2026!" }).to_string(),
                    ))
                    .unwrap()
            };
            for n in 0..3 {
                let response =
                    send(from(&state, caller), sign_in(&format!("p{n}@example.ca"))).await;
                assert_eq!(response.status(), 401, "sign-in {n}");
            }
            let fourth = send(from(&state, caller), sign_in("p3@example.ca")).await;
            assert_eq!(fourth.status(), 429);
            let elsewhere = send(from(&state, [198, 51, 100, 9]), sign_in("p3@example.ca")).await;
            assert_eq!(elsewhere.status(), 401);
            db.drop_schema().await;
        }
    }
}

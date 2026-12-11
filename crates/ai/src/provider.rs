//! The two kinds of route (spec 6.5): the Anthropic Messages API, and any OpenAI-compatible
//! chat endpoint for the second route (OWNER SET). Both on `reqwest` with rustls. Error
//! messages carry the status only: a provider's error body may quote what was sent.

use std::time::Duration;

use reqwest::StatusCode;
use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};

use crate::{BoxFuture, Model, ModelProvider, Part, ProviderError, Reply, base64};

const TIMEOUT: Duration = Duration::from_secs(120);

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("oria-gateway/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("a client with a timeout and a user agent builds")
}

/// 408, 409, 425, 429 and every 5xx are worth another try; other 4xx are not.
fn classify(status: StatusCode) -> ProviderError {
    let text = format!("status {}", status.as_u16());
    if status.is_server_error() || matches!(status.as_u16(), 408 | 409 | 425 | 429) {
        ProviderError::Transient(text)
    } else {
        ProviderError::Permanent(text)
    }
}

fn sending(error: &reqwest::Error) -> ProviderError {
    if error.is_timeout() || error.is_connect() || error.is_request() {
        ProviderError::Transient("the provider did not answer".into())
    } else {
        ProviderError::Permanent("the request could not be sent".into())
    }
}

fn tokens(value: &Value, key: &str) -> u32 {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

async fn post(request: reqwest::RequestBuilder, body: Value) -> Result<Value, ProviderError> {
    let response = request
        .json(&body)
        .send()
        .await
        .map_err(|error| sending(&error))?;
    let status = response.status();
    if !status.is_success() {
        return Err(classify(status));
    }
    response
        .json::<Value>()
        .await
        .map_err(|_| ProviderError::Transient("the answer was not JSON".into()))
}

pub struct Anthropic {
    client: reqwest::Client,
    base: String,
    key: SecretString,
}

impl Anthropic {
    /// `base` is `https://api.anthropic.com` in production.
    pub fn new(base: &str, key: SecretString) -> Self {
        Self {
            client: client(),
            base: base.trim_end_matches('/').to_owned(),
            key,
        }
    }

    fn body(model: Model, system: &str, parts: &[Part], max_tokens: u32) -> Value {
        let content: Vec<Value> = parts
            .iter()
            .map(|part| match part {
                Part::Text(text) => json!({ "type": "text", "text": text }),
                Part::Pdf(bytes) => json!({
                    "type": "document",
                    "source": { "type": "base64", "media_type": "application/pdf", "data": base64::encode(bytes) },
                }),
            })
            .collect();
        json!({
            "model": model.id(),
            "max_tokens": max_tokens,
            "system": system,
            "messages": [{ "role": "user", "content": content }],
        })
    }
}

impl ModelProvider for Anthropic {
    fn name(&self) -> &str {
        "anthropic"
    }

    fn complete<'a>(
        &'a self,
        model: Model,
        system: &'a str,
        parts: &'a [Part],
        max_tokens: u32,
    ) -> BoxFuture<'a, Result<Reply, ProviderError>> {
        Box::pin(async move {
            let request = self
                .client
                .post(format!("{}/v1/messages", self.base))
                .header("x-api-key", self.key.expose_secret())
                .header("anthropic-version", "2023-06-01");
            let answer = post(request, Self::body(model, system, parts, max_tokens)).await?;
            let text: String = answer["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect();
            Ok(Reply {
                text,
                input_tokens: tokens(&answer["usage"], "input_tokens"),
                output_tokens: tokens(&answer["usage"], "output_tokens"),
            })
        })
    }
}

/// An OpenAI-compatible `chat/completions` endpoint. `model_prefix` is put before the model
/// id (for example `anthropic/` on a router).
pub struct OpenAiCompatible {
    client: reqwest::Client,
    base: String,
    key: SecretString,
    model_prefix: String,
}

impl OpenAiCompatible {
    /// A second route: any endpoint that speaks the OpenAI chat format; `model_prefix` goes before each model's name.
    pub fn new(base: &str, key: SecretString, model_prefix: &str) -> Self {
        Self {
            client: client(),
            base: base.trim_end_matches('/').to_owned(),
            key,
            model_prefix: model_prefix.to_owned(),
        }
    }

    fn body(&self, model: Model, system: &str, parts: &[Part], max_tokens: u32) -> Value {
        let content: Vec<Value> = parts
            .iter()
            .map(|part| match part {
                Part::Text(text) => json!({ "type": "text", "text": text }),
                Part::Pdf(bytes) => json!({
                    "type": "file",
                    "file": { "filename": "document.pdf", "file_data": format!("data:application/pdf;base64,{}", base64::encode(bytes)) },
                }),
            })
            .collect();
        json!({
            "model": format!("{}{}", self.model_prefix, model.id()),
            "max_tokens": max_tokens,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": content },
            ],
        })
    }
}

impl ModelProvider for OpenAiCompatible {
    fn name(&self) -> &str {
        "route-2"
    }

    fn complete<'a>(
        &'a self,
        model: Model,
        system: &'a str,
        parts: &'a [Part],
        max_tokens: u32,
    ) -> BoxFuture<'a, Result<Reply, ProviderError>> {
        Box::pin(async move {
            let request = self
                .client
                .post(format!("{}/chat/completions", self.base))
                .bearer_auth(self.key.expose_secret());
            let answer = post(request, self.body(model, system, parts, max_tokens)).await?;
            let text = answer["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            Ok(Reply {
                text,
                input_tokens: tokens(&answer["usage"], "prompt_tokens"),
                output_tokens: tokens(&answer["usage"], "completion_tokens"),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::Json;
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::post;

    use super::*;

    type Seen = Arc<Mutex<Vec<(HeaderMap, Value)>>>;

    /// A local stand-in for a provider: answers `status` and `body` and keeps each request.
    async fn stand_in(path: &'static str, status: StatusCode, body: Value) -> (String, Seen) {
        let seen: Seen = Arc::default();
        let app = axum::Router::new()
            .route(
                path,
                post(
                    move |State(seen): State<Seen>,
                          headers: HeaderMap,
                          Json(request): Json<Value>| {
                        let body = body.clone();
                        async move {
                            seen.lock().unwrap().push((headers, request));
                            (status, Json(body))
                        }
                    },
                ),
            )
            .with_state(seen.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("http://{address}"), seen)
    }

    fn parts() -> Vec<Part> {
        vec![Part::Text("Read this".into()), Part::Pdf(b"%PDF".to_vec())]
    }

    #[tokio::test]
    async fn anthropic_sends_the_messages_shape_and_reads_text_and_usage() {
        let answer = json!({
            "content": [{"type": "text", "text": "{\"a\":"}, {"type": "tool_use"}, {"type": "text", "text": "1}"}],
            "usage": {"input_tokens": 120, "output_tokens": 7},
        });
        let (base, seen) = stand_in("/v1/messages", StatusCode::OK, answer).await;
        let provider = Anthropic::new(
            &format!("{base}/"),
            SecretString::from("sk-test".to_owned()),
        );
        let reply = provider
            .complete(Model::Sonnet, "System", &parts(), 900)
            .await
            .unwrap();
        assert_eq!(
            reply,
            Reply {
                text: "{\"a\":1}".into(),
                input_tokens: 120,
                output_tokens: 7
            }
        );
        let (headers, body) = seen.lock().unwrap()[0].clone();
        assert_eq!(headers["x-api-key"], "sk-test");
        assert_eq!(headers["anthropic-version"], "2023-06-01");
        assert!(
            headers["user-agent"]
                .to_str()
                .unwrap()
                .starts_with("oria-gateway/")
        );
        assert_eq!(body["model"], "claude-sonnet-5-5");
        assert_eq!(body["max_tokens"], 900);
        assert_eq!(body["system"], "System");
        assert_eq!(
            body["messages"][0]["content"][1]["source"]["data"],
            "JVBERg=="
        );
        assert_eq!(provider.name(), "anthropic");
    }

    #[tokio::test]
    async fn openai_compatible_sends_chat_completions_and_reads_the_choice() {
        let answer = json!({
            "choices": [{"message": {"content": "hello"}}],
            "usage": {"prompt_tokens": 50, "completion_tokens": 2},
        });
        let (base, seen) = stand_in("/chat/completions", StatusCode::OK, answer).await;
        let provider =
            OpenAiCompatible::new(&base, SecretString::from("key-2".to_owned()), "anthropic/");
        let reply = provider
            .complete(Model::Haiku, "System", &parts(), 100)
            .await
            .unwrap();
        assert_eq!(
            reply,
            Reply {
                text: "hello".into(),
                input_tokens: 50,
                output_tokens: 2
            }
        );
        let (headers, body) = seen.lock().unwrap()[0].clone();
        assert_eq!(headers["authorization"], "Bearer key-2");
        assert_eq!(body["model"], "anthropic/claude-haiku-5-5");
        assert_eq!(
            body["messages"][0],
            json!({"role": "system", "content": "System"})
        );
        assert_eq!(
            body["messages"][1]["content"][1]["file"]["file_data"],
            "data:application/pdf;base64,JVBERg=="
        );
        assert_eq!(provider.name(), "route-2");
    }

    #[tokio::test]
    async fn statuses_are_sorted_into_retry_or_not_and_never_quote_the_body() {
        for (status, transient) in [
            (StatusCode::TOO_MANY_REQUESTS, true),
            (StatusCode::from_u16(529).unwrap(), true),
            (StatusCode::BAD_REQUEST, false),
            (StatusCode::UNAUTHORIZED, false),
        ] {
            let (base, _) = stand_in(
                "/v1/messages",
                status,
                json!({"error": {"message": "your prompt was: secret"}}),
            )
            .await;
            let provider = Anthropic::new(&base, SecretString::from("k".to_owned()));
            let error = provider
                .complete(Model::Haiku, "", &[], 1)
                .await
                .unwrap_err();
            let text = match &error {
                ProviderError::Transient(text) => {
                    assert!(transient, "{status}");
                    text
                }
                ProviderError::Permanent(text) => {
                    assert!(!transient, "{status}");
                    text
                }
            };
            assert_eq!(text, &format!("status {}", status.as_u16()));
        }
        // Nothing listening: a transient failure.
        let provider = Anthropic::new("http://127.0.0.1:9", SecretString::from("k".to_owned()));
        assert!(matches!(
            provider.complete(Model::Haiku, "", &[], 1).await,
            Err(ProviderError::Transient(_))
        ));
        // A success that is not JSON is worth another try.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = axum::Router::new().route("/v1/messages", post(|| async { "plain text" }));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let provider = Anthropic::new(
            &format!("http://{address}"),
            SecretString::from("k".to_owned()),
        );
        assert!(matches!(
            provider.complete(Model::Haiku, "", &[], 1).await,
            Err(ProviderError::Transient(_))
        ));
    }
}

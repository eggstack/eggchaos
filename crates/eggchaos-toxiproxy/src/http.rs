use serde_json::{json, Value};

use crate::adapter::ToxiproxyAdapter;
use crate::error::CompatError;
use crate::model::{ProxyInput, ProxyUpdate, Toxic, ToxicUpdate};

/// A v2.12-compatible HTTP listener backed by [`ToxiproxyAdapter`].
pub struct ToxiproxyHttp;

/// Handle for a compatibility listener.
pub struct ToxiproxyHttpHandle {
    local_addr: std::net::SocketAddr,
    server: Option<eggserve_server::ServerHandle>,
}

impl ToxiproxyHttpHandle {
    /// Return the actual bound address.
    pub fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }
    /// Request shutdown.
    pub fn shutdown(&self) {
        if let Some(server) = &self.server {
            server.shutdown();
        }
    }
    /// Wait for shutdown.
    pub async fn wait(mut self) {
        if let Some(server) = self.server.take() {
            server.wait().await;
        }
    }
}

impl ToxiproxyHttp {
    /// Start the unauthenticated compatibility API on a loopback listener.
    ///
    /// Non-loopback binds are refused; use [`Self::start_with_public_bind`]
    /// only after explicitly deciding how this unauthenticated API is protected.
    pub async fn start(
        bind: std::net::SocketAddr,
        adapter: ToxiproxyAdapter,
    ) -> Result<ToxiproxyHttpHandle, CompatError> {
        if !bind.ip().is_loopback() {
            return Err(CompatError::new(
                500,
                "non-loopback Toxiproxy binds require explicit start_with_public_bind opt-in",
            ));
        }
        Self::start_inner(bind, adapter).await
    }

    /// Start the unauthenticated API with explicit public-bind intent.
    /// Protect non-loopback exposure with network controls and trusted TLS.
    pub async fn start_with_public_bind(
        bind: std::net::SocketAddr,
        adapter: ToxiproxyAdapter,
    ) -> Result<ToxiproxyHttpHandle, CompatError> {
        Self::start_inner(bind, adapter).await
    }

    async fn start_inner(
        bind: std::net::SocketAddr,
        adapter: ToxiproxyAdapter,
    ) -> Result<ToxiproxyHttpHandle, CompatError> {
        let listener = tokio::net::TcpListener::bind(bind)
            .await
            .map_err(|error| CompatError::new(500, error.to_string()))?;
        let local_addr = listener
            .local_addr()
            .map_err(|error| CompatError::new(500, error.to_string()))?;
        let runtime = eggserve_server::RuntimeConfig {
            max_request_body_bytes: 1024 * 1024,
            max_connections: 128,
            ..eggserve_server::RuntimeConfig::default()
        };
        let service = eggserve_server::service_fn_with_policy(
            move |request: eggserve_primitives::Request| {
                let adapter = adapter.clone();
                async move { compatibility_request(request, adapter).await }
            },
            eggserve_primitives::RequestBodyPolicy::Buffer {
                max_bytes: 1024 * 1024,
            },
        );
        let server = eggserve_server::Server::builder()
            .runtime(runtime)
            .from_listener(listener)
            .build()
            .map_err(|error| CompatError::new(500, error.to_string()))?;
        let handle = server
            .start_with_service(service)
            .await
            .map_err(|error| CompatError::new(500, error.to_string()))?;
        Ok(ToxiproxyHttpHandle {
            local_addr,
            server: Some(handle),
        })
    }
}

fn status(code: u16) -> eggserve_primitives::StatusCode {
    match code {
        200 => eggserve_primitives::StatusCode::OK,
        201 => eggserve_primitives::StatusCode::CREATED,
        204 => eggserve_primitives::StatusCode::NO_CONTENT,
        400 => eggserve_primitives::StatusCode::BAD_REQUEST,
        404 => eggserve_primitives::StatusCode::NOT_FOUND,
        500 => eggserve_primitives::StatusCode::INTERNAL_SERVER_ERROR,
        other => eggserve_primitives::StatusCode::new(other)
            .unwrap_or(eggserve_primitives::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

fn json_value(code: u16, value: &Value) -> eggserve_primitives::Response {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    eggserve_primitives::Response::builder()
        .status(status(code))
        .header("content-type", "application/json")
        .unwrap()
        .body(eggserve_primitives::ResponseBody::Bytes(body))
        .unwrap()
}

#[allow(clippy::needless_pass_by_value)]
fn error_response(error: CompatError) -> eggserve_primitives::Response {
    let body = serde_json::to_vec(&json!({"error": error.message, "status": error.status}))
        .unwrap_or_else(|_| b"{}".to_vec());
    eggserve_primitives::Response::builder()
        .status(status(error.status))
        .header("content-type", "text/plain; charset=utf-8")
        .unwrap()
        .body(eggserve_primitives::ResponseBody::Bytes(body))
        .unwrap()
}

fn empty_response(code: u16) -> eggserve_primitives::Response {
    eggserve_primitives::Response::builder()
        .status(status(code))
        .body(eggserve_primitives::ResponseBody::Bytes(Vec::new()))
        .unwrap()
}

fn unknown_route() -> eggserve_primitives::Response {
    eggserve_primitives::Response::builder()
        .status(status(404))
        .header("content-type", "text/plain; charset=utf-8")
        .unwrap()
        .body(eggserve_primitives::ResponseBody::Bytes(
            b"404 page not found\n".to_vec(),
        ))
        .unwrap()
}

fn parse_json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, CompatError> {
    serde_json::from_slice(bytes).map_err(CompatError::bad_body)
}

#[allow(clippy::too_many_lines)]
async fn compatibility_request(
    request: eggserve_primitives::Request,
    adapter: ToxiproxyAdapter,
) -> Result<eggserve_primitives::Response, eggserve_server::ServiceError> {
    let (head, body, _) = request.into_parts();
    let method = head.method().as_str().to_owned();
    let path = head.target().path().to_owned();
    let bytes = body
        .read_all()
        .await
        .map_err(|e| eggserve_server::ServiceError::rejected(413, e.to_string()))?;
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    let response = match (method.as_str(), segments.as_slice()) {
        ("GET", ["version"]) => {
            let body = serde_json::to_vec(&json!({"version": adapter.version()}))
                .unwrap_or_else(|_| b"{}".to_vec());
            eggserve_primitives::Response::builder()
                .status(status(200))
                .header("content-type", "application/json;charset=utf-8")
                .unwrap()
                .body(eggserve_primitives::ResponseBody::Bytes(body))
                .unwrap()
        }
        ("GET", ["proxies"]) => match adapter.list_json().await {
            Ok(proxies) => json_value(
                200,
                &Value::Object(
                    proxies
                        .into_iter()
                        .collect::<serde_json::Map<String, Value>>(),
                ),
            ),
            Err(error) => error_response(error),
        },
        ("POST", ["proxies"]) => {
            let input: ProxyInput = match parse_json(&bytes) {
                Ok(input) => input,
                Err(error) => return Ok(error_response(error)),
            };
            match adapter.create(input).await {
                Ok(value) => json_value(201, &value),
                Err(error) => error_response(error),
            }
        }
        ("POST", ["populate"]) => {
            if bytes.iter().all(u8::is_ascii_whitespace) {
                return Ok(error_response(CompatError::bad_body("EOF")));
            }
            let inputs: Vec<ProxyInput> = match parse_json(&bytes) {
                Ok(inputs) => inputs,
                Err(error) => return Ok(error_response(error)),
            };
            if inputs.is_empty() {
                return Ok(json_value(201, &json!({"proxies": Value::Null})));
            }
            match adapter.populate(inputs).await {
                Ok(value) => json_value(201, &value),
                Err(error) => {
                    if error.status == 400 && error.message.contains("at proxy") {
                        // Oracle-exact missing-name shape carries "proxies":null.
                        json_value(
                            400,
                            &json!({"error": error.message, "status": 400, "proxies": Value::Null}),
                        )
                    } else {
                        error_response(error)
                    }
                }
            }
        }
        ("GET", ["proxies", name]) => match adapter.proxy_json(name).await {
            Ok(Some(value)) => json_value(200, &value),
            Ok(None) => error_response(CompatError::proxy_not_found()),
            Err(error) => error_response(error),
        },
        ("POST" | "PATCH", ["proxies", name]) => {
            let update: ProxyUpdate = match parse_json(&bytes) {
                Ok(update) => update,
                Err(error) => return Ok(error_response(error)),
            };
            match adapter.update(name, update).await {
                Ok(value) => json_value(200, &value),
                Err(error) => error_response(error),
            }
        }
        ("DELETE", ["proxies", name]) => match adapter.delete(name).await {
            Ok(()) => empty_response(204),
            Err(error) => error_response(error),
        },
        ("GET", ["proxies", proxy, "toxics"]) => match adapter.list_toxics(proxy).await {
            Ok(toxics) => json_value(200, &Value::Array(toxics)),
            Err(error) => error_response(error),
        },
        ("POST", ["proxies", proxy, "toxics"]) => {
            let toxic: Toxic = match parse_json(&bytes) {
                Ok(toxic) => toxic,
                Err(error) => return Ok(error_response(error)),
            };
            match adapter.add_toxic(proxy, toxic).await {
                Ok(value) => json_value(200, &value),
                Err(error) => error_response(error),
            }
        }
        ("GET", ["proxies", proxy, "toxics", name]) => match adapter.get_toxic(proxy, name).await {
            Ok(value) => json_value(200, &value),
            Err(error) => error_response(error),
        },
        ("POST" | "PATCH", ["proxies", proxy, "toxics", name]) => {
            let update: ToxicUpdate = match parse_json(&bytes) {
                Ok(update) => update,
                Err(error) => return Ok(error_response(error)),
            };
            match adapter.update_toxic(proxy, name, update).await {
                Ok(value) => json_value(200, &value),
                Err(error) => error_response(error),
            }
        }
        ("DELETE", ["proxies", proxy, "toxics", name]) => {
            match adapter.remove_toxic(proxy, name).await {
                Ok(()) => empty_response(204),
                Err(error) => error_response(error),
            }
        }
        ("POST", ["reset"]) => match adapter.reset().await {
            Ok(()) => empty_response(204),
            Err(error) => error_response(error),
        },
        _ => unknown_route(),
    };
    Ok(response)
}

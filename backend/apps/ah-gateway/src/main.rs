use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use axum::{
    body::Body,
    extract::{Request, State},
    http::{header, HeaderValue, Method, StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use axum_server::tls_rustls::RustlsConfig;
use hyper_util::{client::legacy::connect::HttpConnector, rt::TokioExecutor};
use rustls::ServerConfig;
use rustls_pemfile::{certs, private_key};
use serde_json::json;
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    services::ServeDir,
    set_header::SetResponseHeaderLayer,
    trace::TraceLayer,
};
use tracing::info;

type HttpClient = hyper_util::client::legacy::Client<HttpConnector, Body>;

#[derive(Clone)]
struct AppState {
    client: HttpClient,
    api_upstream: String,
    index_html: Arc<Vec<u8>>,
}

#[tokio::main]
async fn main() -> Result<()> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ah_gateway=info".into()),
        )
        .init();

    let listen: SocketAddr = std::env::var("GATEWAY_LISTEN")
        .unwrap_or_else(|_| "0.0.0.0:4433".into())
        .parse()
        .context("GATEWAY_LISTEN")?;
    let api_upstream =
        std::env::var("API_UPSTREAM").unwrap_or_else(|_| "http://127.0.0.1:8090".into());
    let cert = PathBuf::from(
        std::env::var("TLS_CERT").unwrap_or_else(|_| "../../certs/server.crt".into()),
    );
    let key = PathBuf::from(
        std::env::var("TLS_KEY").unwrap_or_else(|_| "../../certs/server.key".into()),
    );
    let static_dir = PathBuf::from(
        std::env::var("STATIC_DIR").unwrap_or_else(|_| "../../console/dist".into()),
    );

    if !cert.exists() || !key.exists() {
        bail!("TLS cert/key missing at {} / {}", cert.display(), key.display());
    }

    let index_path = static_dir.join("index.html");
    let index_html = Arc::new(
        std::fs::read(&index_path).with_context(|| format!("read {}", index_path.display()))?,
    );

    let tls = load_tls13_config(&cert, &key)?;

    let mut connector = HttpConnector::new();
    connector.set_nodelay(true);
    connector.set_connect_timeout(Some(Duration::from_secs(5)));
    let client = hyper_util::client::legacy::Client::builder(TokioExecutor::new()).build(connector);

    let state = AppState {
        client,
        api_upstream,
        index_html,
    };

    let allowed_origins = [
        "https://127.0.0.1:4433",
        "https://localhost:4433",
        "https://server-ah.local:4433",
        "http://127.0.0.1:5173",
        "http://localhost:5173",
    ];
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin, _| {
            allowed_origins
                .iter()
                .any(|o| origin.as_bytes() == o.as_bytes())
        }))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
            Method::PATCH,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
            header::HeaderName::from_static("x-admin-key"),
        ])
        .allow_credentials(true)
        .max_age(Duration::from_secs(600));

    let assets = ServeDir::new(static_dir.join("assets"));
    let sites = ServeDir::new(static_dir.join("sites"));
    let brand = ServeDir::new(static_dir.join("brand"));

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/{*rest}", axum::routing::any(proxy_api))
        .nest_service("/assets", assets)
        .nest_service("/sites", sites)
        .nest_service("/brand", brand)
        .fallback(spa_fallback)
        .layer(middleware::from_fn(security_headers))
        .layer(SetResponseHeaderLayer::overriding(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=63072000; includeSubDomains; preload"),
        ))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(Arc::new(state));

    info!(%listen, "ah-gateway HTTPS listening (TLS 1.3)");
    axum_server::bind_rustls(listen, tls)
        .serve(app.into_make_service())
        .await?;
    Ok(())
}

fn load_tls13_config(cert_path: &PathBuf, key_path: &PathBuf) -> Result<RustlsConfig> {
    let cert_bytes = std::fs::read(cert_path).context("read cert")?;
    let key_bytes = std::fs::read(key_path).context("read key")?;

    let mut cert_reader = std::io::Cursor::new(cert_bytes);
    let certs = certs(&mut cert_reader)
        .collect::<Result<Vec<_>, _>>()
        .context("parse certs")?;
    if certs.is_empty() {
        bail!("no certificates in {}", cert_path.display());
    }

    let mut key_reader = std::io::Cursor::new(key_bytes);
    let key = private_key(&mut key_reader)
        .context("parse key")?
        .ok_or_else(|| anyhow::anyhow!("no private key in {}", key_path.display()))?;

    let mut config = ServerConfig::builder_with_protocol_versions(&[&rustls::version::TLS13])
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("build rustls ServerConfig")?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];

    Ok(RustlsConfig::from_config(Arc::new(config)))
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("geolocation=(), microphone=(), camera=()"),
    );
    headers.insert(
        header::HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        header::HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; \
             script-src 'self'; \
             style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; \
             font-src 'self' https://fonts.gstatic.com data:; \
             img-src 'self' data:; \
             connect-src 'self'; \
             frame-ancestors 'none'; \
             base-uri 'self'; \
             form-action 'self'",
        ),
    );
    resp
}

async fn health() -> impl IntoResponse {
    axum::Json(json!({
        "ok": true,
        "service": "ah-gateway",
        "version": env!("CARGO_PKG_VERSION"),
        "tls": "1.3",
        "security": "hardened"
    }))
}

async fn spa_fallback(State(state): State<Arc<AppState>>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(Body::from(state.index_html.as_ref().clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn proxy_api(
    State(state): State<Arc<AppState>>,
    req: Request,
) -> Result<Response, (StatusCode, String)> {
    let path = req.uri().path_and_query().map(|x| x.as_str()).unwrap_or("/");
    let target = format!("{}{}", state.api_upstream.trim_end_matches('/'), path);
    let uri: Uri = target
        .parse()
        .map_err(|e: http::uri::InvalidUri| (StatusCode::BAD_GATEWAY, e.to_string()))?;

    let (parts, body) = req.into_parts();
    let mut builder = Request::builder().method(parts.method).uri(uri);
    for (k, v) in parts.headers.iter() {
        if k == header::HOST {
            continue;
        }
        builder = builder.header(k, v);
    }
    let outbound = builder
        .body(body)
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;

    let resp = state
        .client
        .request(outbound)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(resp.into_response())
}

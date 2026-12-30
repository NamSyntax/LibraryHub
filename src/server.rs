use crate::store::{self, Error};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use jiff::ZonedDateTime;
use rusqlite::Connection;
use serde_json::json;
use std::sync::{Arc, Mutex};

struct Desk {
    conn: Mutex<Connection>,
    host: String,
    token: String,
    demo: bool,
}
type Shared = Arc<Desk>;

async fn guard(State(s): State<Shared>, req: Request, next: Next) -> Response {
    let h = req.headers();
    if h.get(header::HOST).is_none_or(|v| v != s.host.as_str())
        || h.get(header::ORIGIN)
            .is_some_and(|v| v != format!("http://{}", s.host).as_str())
        || (req.uri().path().starts_with("/api/")
            && h.get(header::AUTHORIZATION)
                .is_none_or(|v| v != s.token.as_str()))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'self'; frame-ancestors 'none'; object-src 'none'; base-uri 'none'; form-action 'self'"));
    response
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            Error::Invalid(s) => (StatusCode::UNPROCESSABLE_ENTITY, s),
            Error::Stale => (StatusCode::CONFLICT, self.to_string()),
            _ => {
                eprintln!("{self}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Storage error. Check the terminal and available disk space, then reload."
                        .into(),
                )
            }
        };
        (status, Json(json!({"error":msg}))).into_response()
    }
}
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> store::Result<T> + Send + 'static,
) -> store::Result<Json<T>> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| std::io::Error::other("Worker stopped"))?
        .map(Json)
}
async fn load(State(s): State<Shared>) -> store::Result<Json<store::Snapshot>> {
    blocking(move || {
        let mut c = s
            .conn
            .lock()
            .map_err(|_| std::io::Error::other("Restart the desk"))?;
        store::snapshot(&mut c, ZonedDateTime::now().date(), s.demo)
    })
    .await
}
async fn save(
    State(s): State<Shared>,
    Json(req): Json<store::Request>,
) -> store::Result<StatusCode> {
    let _ = blocking(move || {
        let mut c = s
            .conn
            .lock()
            .map_err(|_| std::io::Error::other("Restart the desk"))?;
        store::apply(&mut c, req, ZonedDateTime::now().date())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn preview(body: String) -> store::Result<Json<Vec<store::Copy>>> {
    blocking(move || store::preview(&body)).await
}

async fn labels(Json(codes): Json<Vec<String>>) -> store::Result<Json<Vec<store::Barcode>>> {
    store::labels(codes).map(Json)
}

pub async fn serve(c: Connection, demo: bool, port: u16) -> Result<(), Box<dyn std::error::Error>> {
    let socket = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let host = socket.local_addr()?.to_string();
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "OS randomness unavailable")?;
    let token = bytes.iter().map(|v| format!("{v:02x}")).collect::<String>();
    let state = Arc::new(Desk {
        conn: Mutex::new(c),
        host: host.clone(),
        token: format!("Bearer {token}"),
        demo,
    });
    let app = Router::new()
        .route("/", get(async || Html(include_str!("../web/index.html"))))
        .route(
            "/app.js",
            get(async || {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route(
            "/desk.css",
            get(async || {
                (
                    [("content-type", "text/css; charset=utf-8")],
                    include_str!("../web/desk.css"),
                )
            }),
        )
        .route(
            "/mark.svg",
            get(async || {
                (
                    [("content-type", "image/svg+xml")],
                    include_str!("../web/mark.svg"),
                )
            }),
        )
        .route(
            "/api.js",
            get(async || {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    include_str!("../web/api.js"),
                )
            }),
        )
        .route(
            "/catalog.js",
            get(async || {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    include_str!("../web/catalog.js"),
                )
            }),
        )
        .route("/api/desk", get(load).post(save))
        .route("/api/preview", post(preview))
        .route("/api/labels", post(labels))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state);
    if demo {
        println!("Demo library · discarded on exit")
    }
    println!(
        "Open this private link on this computer. Press Ctrl+C to stop.\nhttp://{host}/#{token}"
    );
    axum::serve(socket, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

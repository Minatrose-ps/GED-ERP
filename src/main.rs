//! SilverDoc — documentation de l'ERP SilverCS.
//! Un seul exécutable : serveur web + base SQLite + interface embarquée.
mod annotate;
mod api;
mod db;
mod export;
mod import_pages;
mod md;
mod refs;
mod schema;
mod templates;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::{StatusCode, header},
    response::IntoResponse,
    routing::get,
};

macro_rules! asset {
    ($path:literal, $mime:literal) => {
        get(|| async { ([(header::CONTENT_TYPE, $mime), (header::CACHE_CONTROL, "no-cache")], include_str!(concat!("../", $path))) })
    };
}

pub fn app(state: api::AppState) -> Router {
    Router::new()
        .route("/", asset!("static/index.html", "text/html; charset=utf-8"))
        .route("/print.html", asset!("static/print.html", "text/html; charset=utf-8"))
        .route("/app.css", asset!("static/app.css", "text/css; charset=utf-8"))
        .route("/app.js", asset!("static/app.js", "text/javascript; charset=utf-8"))
        .route("/editor.js", asset!("static/editor.js", "text/javascript; charset=utf-8"))
        .route("/viewer.js", asset!("static/viewer.js", "text/javascript; charset=utf-8"))
        .route("/util.js", asset!("static/util.js", "text/javascript; charset=utf-8"))
        .route("/schema.js", asset!("static/schema.js", "text/javascript; charset=utf-8"))
        .route("/docs/notice-copilot-schema.md", asset!("docs/notice-copilot-schema.md", "text/markdown; charset=utf-8"))
        .route("/docs/notice-copilot-pages.md", asset!("docs/notice-copilot-pages.md", "text/markdown; charset=utf-8"))
        .route("/docs/exemple-schema.json", asset!("docs/exemple-schema.json", "application/json"))
        .route("/docs/exemple-pages.json", asset!("docs/exemple-pages.json", "application/json"))
        .merge(api::routes())
        .merge(schema::routes())
        .merge(import_pages::routes())
        .merge(export::routes())
        .fallback(|| async { (StatusCode::NOT_FOUND, "Introuvable").into_response() })
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .with_state(state)
}

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!("SilverDoc {}\n\nOptions :\n  --port 8080          port HTTP\n  --host 127.0.0.1     adresse d'écoute (0.0.0.0 pour l'ouvrir au réseau)\n  --db silverdoc.db    fichier de base de données\n  --open               ouvre le navigateur au démarrage\n\nVariable SILVERDOC_BROWSER : chemin d'Edge/Chrome pour l'export PDF (détecté sinon).", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let port: u16 = arg("--port").and_then(|p| p.parse().ok()).unwrap_or(8080);
    let host = arg("--host").unwrap_or_else(|| "127.0.0.1".into());
    let path = arg("--db").unwrap_or_else(|| "silverdoc.db".into());
    let db = db::open(&path)?;
    db::seed(&db.lock().unwrap())?;
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    let url = format!("http://{}:{port}/", if host == "0.0.0.0" { "localhost" } else { &host });
    println!("SilverDoc démarré : {url}  (base : {path})");
    match export::find_browser() {
        Some(b) => println!("Export PDF via : {}", b.display()),
        None => println!("Aucun Edge/Chrome détecté : l'export PDF passera par l'impression du navigateur."),
    }
    if std::env::args().any(|a| a == "--open") {
        #[cfg(windows)]
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", &url]).spawn();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(&url).spawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }
    axum::serve(listener, app(api::AppState { db, port })).await?;
    Ok(())
}

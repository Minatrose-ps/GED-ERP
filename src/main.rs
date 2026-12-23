#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! SilverDoc — documentation de l'ERP SilverCS.
//! Un seul exécutable : serveur web + base SQLite + interface embarquée.
mod annotate;
mod api;
mod cartouche;
mod comptes;
mod corbeille;
mod db;
mod doc;
mod export;
mod fichiers;
mod graph;
mod import_pages;
mod md;
mod nettoyage;
mod refs;
mod sauvegarde;
mod schema;
mod templates;
mod update;

/// Message affiché dans la console (s'il y en a une) et ajouté au journal `silverdoc.log`
/// du dossier de données (l'application installée n'a pas de console).
#[macro_export]
macro_rules! say { ($($t:tt)*) => { $crate::log_line(&format!($($t)*)) }; }

pub fn log_line(msg: &str) {
    use std::io::Write;
    println!("{msg}");
    let _ = std::fs::create_dir_all(data_dir());
    let f = data_dir().join("silverdoc.log");
    if std::fs::metadata(&f).map(|m| m.len() > 1_000_000).unwrap_or(false) { let _ = std::fs::rename(&f, data_dir().join("silverdoc.log.1")); }
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(o, "[{t}] {msg}");
    }
}

/// Erreur bloquante au démarrage : journalisée, puis le journal est ouvert pour que l'utilisateur la voie.
fn fatal(msg: &str) -> ! {
    say!("ERREUR : {msg}");
    use std::io::IsTerminal;
    if !std::io::stdout().is_terminal() { open_path(&data_dir().join("silverdoc.log").to_string_lossy()); }
    std::process::exit(1)
}

/// Chemin du programme au démarrage (sert à le relancer après une mise à jour).
pub static EXE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};

macro_rules! asset {
    ($path:literal, $mime:literal) => {
        get(|h: HeaderMap| async move { embedded(&h, $mime, include_bytes!(concat!("../", $path))) })
    };
}

macro_rules! bin {
    ($path:literal, $mime:literal) => {
        get(|| async { ([(header::CONTENT_TYPE, $mime), (header::CACHE_CONTROL, "max-age=3600")], &include_bytes!(concat!("../", $path))[..]) })
    };
}

/// Fichier de l'interface, embarqué dans le programme. Le navigateur redemande à chaque fois s'il a
/// changé (mise à jour) et garde sa copie si l'empreinte est la même.
fn embedded(h: &HeaderMap, mime: &'static str, body: &'static [u8]) -> Response {
    use std::hash::{Hash, Hasher};
    let mut hash = std::hash::DefaultHasher::new();
    body.hash(&mut hash);
    let tag = format!("\"{:x}\"", hash.finish());
    let head = [(header::CONTENT_TYPE, mime.to_string()), (header::CACHE_CONTROL, "no-cache".into()), (header::ETAG, tag.clone())];
    if h.get(header::IF_NONE_MATCH).is_some_and(|t| t.as_bytes() == tag.as_bytes()) { return (StatusCode::NOT_MODIFIED, head).into_response(); }
    (head, body).into_response()
}

/// Seule l'interface de SilverDoc doit pouvoir lui parler (les comptes sont contrôlés ensuite, voir `comptes`). Un site
/// ouvert dans le même navigateur ne peut ni lire ni modifier la documentation.
fn allowed(h: &HeaderMap, local_only: bool) -> bool {
    let text = |k: header::HeaderName| h.get(k).map(|v| v.to_str().unwrap_or("?"));
    let host = text(header::HOST).unwrap_or("");
    let name = if let Some(v6) = host.strip_prefix('[') { v6.split(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
    if local_only && !["127.0.0.1", "localhost", "::1", ""].contains(&name.to_ascii_lowercase().as_str()) { return false; }
    text(header::ORIGIN).is_none_or(|o| o.split_once("://").is_some_and(|(_, o)| o.eq_ignore_ascii_case(host)))
}

pub fn app(state: api::AppState, local_only: bool) -> Router {
    Router::new()
        .route("/", asset!("static/index.html", "text/html; charset=utf-8"))
        .route("/print.html", get(|h: HeaderMap, q: axum::extract::RawQuery| async move {
            let mut r = embedded(&h, "text/html; charset=utf-8", include_bytes!("../static/print.html"));
            if let Some(c) = comptes::render_cookie(q.0.as_deref()) { r.headers_mut().insert(header::SET_COOKIE, c); }
            r
        }))
        .route("/app.css", asset!("static/app.css", "text/css; charset=utf-8"))
        .route("/theme-doux.css", asset!("static/theme-doux.css", "text/css; charset=utf-8"))
        .route("/app.js", asset!("static/app.js", "text/javascript; charset=utf-8"))
        .route("/etat.js", asset!("static/etat.js", "text/javascript; charset=utf-8"))
        .route("/theme.js", asset!("static/theme.js", "text/javascript; charset=utf-8"))
        .route("/arbre.js", asset!("static/arbre.js", "text/javascript; charset=utf-8"))
        .route("/dossiers.js", asset!("static/dossiers.js", "text/javascript; charset=utf-8"))
        .route("/espaces.js", asset!("static/espaces.js", "text/javascript; charset=utf-8"))
        .route("/pages.js", asset!("static/pages.js", "text/javascript; charset=utf-8"))
        .route("/projet.js", asset!("static/projet.js", "text/javascript; charset=utf-8"))
        .route("/fiche.js", asset!("static/fiche.js", "text/javascript; charset=utf-8"))
        .route("/recherche.js", asset!("static/recherche.js", "text/javascript; charset=utf-8"))
        .route("/reglages.js", asset!("static/reglages.js", "text/javascript; charset=utf-8"))
        .route("/maj.js", asset!("static/maj.js", "text/javascript; charset=utf-8"))
        .route("/import.js", asset!("static/import.js", "text/javascript; charset=utf-8"))
        .route("/corbeille.js", asset!("static/corbeille.js", "text/javascript; charset=utf-8"))
        .route("/brouillon.js", asset!("static/brouillon.js", "text/javascript; charset=utf-8"))
        .route("/nettoyage.js", asset!("static/nettoyage.js", "text/javascript; charset=utf-8"))
        .route("/comptes.js", asset!("static/comptes.js", "text/javascript; charset=utf-8"))
        .route("/m365.js", asset!("static/m365.js", "text/javascript; charset=utf-8"))
        .route("/effects.js", asset!("static/effects.js", "text/javascript; charset=utf-8"))
        .route("/editor.js", asset!("static/editor.js", "text/javascript; charset=utf-8"))
        .route("/viewer.js", asset!("static/viewer.js", "text/javascript; charset=utf-8"))
        .route("/util.js", asset!("static/util.js", "text/javascript; charset=utf-8"))
        .route("/schema.js", asset!("static/schema.js", "text/javascript; charset=utf-8"))
        .route("/diagram.js", asset!("static/diagram.js", "text/javascript; charset=utf-8"))
        .route("/sauvegarde.js", asset!("static/sauvegarde.js", "text/javascript; charset=utf-8"))
        .route("/slash.js", asset!("static/slash.js", "text/javascript; charset=utf-8"))
        .route("/diagram-icons.js", asset!("static/diagram-icons.js", "text/javascript; charset=utf-8"))
        .route("/cdc.js", asset!("static/cdc.js", "text/javascript; charset=utf-8"))
        .route("/tpleditor.js", asset!("static/tpleditor.js", "text/javascript; charset=utf-8"))
        .route("/tpl/couverture.jpg", bin!("static/tpl/couverture.jpg", "image/jpeg"))
        .route("/tpl/lisere.png", bin!("static/tpl/lisere.png", "image/png"))
        .route("/tpl/logo-hutchinson.png", bin!("static/tpl/logo-hutchinson.png", "image/png"))
        .route("/tpl/logo-itpss.png", bin!("static/tpl/logo-itpss.png", "image/png"))
        .route("/tpl/we-make-it-possible.png", bin!("static/tpl/we-make-it-possible.png", "image/png"))
        .route("/docs/notice-copilot-schema.md", asset!("docs/notice-copilot-schema.md", "text/markdown; charset=utf-8"))
        .route("/docs/notice-copilot-pages.md", asset!("docs/notice-copilot-pages.md", "text/markdown; charset=utf-8"))
        .route("/docs/exemple-schema.json", asset!("docs/exemple-schema.json", "application/json"))
        .route("/docs/exemple-pages.json", asset!("docs/exemple-pages.json", "application/json"))
        .merge(api::routes())
        .merge(schema::routes())
        .merge(import_pages::routes())
        .merge(export::routes())
        .merge(cartouche::routes())
        .merge(doc::routes())
        .merge(fichiers::routes())
        .merge(update::routes())
        .merge(sauvegarde::routes())
        .merge(corbeille::routes())
        .merge(nettoyage::routes())
        .merge(comptes::routes())
        .merge(graph::routes())
        .fallback(|| async { (StatusCode::NOT_FOUND, "Introuvable").into_response() })
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .layer(axum::middleware::from_fn_with_state(state.clone(), comptes::guard))
        .layer(axum::middleware::from_fn(move |req: axum::extract::Request, next: axum::middleware::Next| async move {
            if allowed(req.headers(), local_only) { next.run(req).await } else { (StatusCode::FORBIDDEN, "Accès refusé").into_response() }
        }))
        .with_state(state)
}

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

/// Dossier de données stable, indépendant du dossier où l'on décompresse le programme :
/// une mise à jour (nouveau zip) retrouve donc toujours les mêmes données.
pub fn data_dir() -> std::path::PathBuf {
    use std::path::PathBuf;
    if let Some(d) = std::env::var_os("SILVERDOC_DATA") { return PathBuf::from(d); }
    #[cfg(windows)]
    if let Some(a) = std::env::var_os("APPDATA") { return PathBuf::from(a).join("SilverDoc"); }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    #[cfg(target_os = "macos")]
    return home.join("Library/Application Support/SilverDoc");
    #[allow(unreachable_code)]
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share")).join("silverdoc")
}

/// Chemin de la base par défaut. Si une ancienne base `silverdoc.db` existe à côté du
/// programme (versions précédentes), elle est recopiée une fois dans le dossier de données.
fn default_db_path() -> anyhow::Result<String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let target = dir.join("silverdoc.db");
    if !target.exists() {
        let mut olds = vec![std::path::PathBuf::from("silverdoc.db")];
        if let Some(exe_dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) { olds.push(exe_dir.join("silverdoc.db")); }
        if let Some(old) = olds.into_iter().find(|o| o.exists()) {
            let c = rusqlite::Connection::open(&old)?;
            c.execute("VACUUM INTO ?1", [target.to_string_lossy().to_string()])?;
            say!("Ancienne base {} recopiée dans {} (l'original n'est pas modifié).", old.display(), target.display());
        }
    }
    Ok(target.to_string_lossy().into_owned())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!("SilverDoc {}\n\nOptions :\n  --port 8080          port HTTP\n  --host 127.0.0.1     adresse d'écoute (0.0.0.0 pour l'ouvrir au réseau)\n  --db FICHIER         base de données (défaut : dossier de données, voir ci-dessous)\n  --onglet             ouvre SilverDoc dans un onglet du navigateur (et non dans sa propre fenêtre)\n  --retirer-comptes    supprime tous les comptes (mot de passe administrateur perdu)\n  --sans-fenetre       n'ouvre rien au démarrage (serveur seul)\n\nDonnées par défaut :\n  Mac     ~/Library/Application Support/SilverDoc/silverdoc.db\n  Windows %APPDATA%\\SilverDoc\\silverdoc.db\n  Une sauvegarde est faite à chaque démarrage dans le sous-dossier backups/.\nVariable SILVERDOC_DATA : autre dossier de données.\nVariable SILVERDOC_BROWSER : chemin d'Edge/Chrome pour l'export PDF (détecté sinon).", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let _ = EXE.set(std::env::current_exe().unwrap_or_default());
    // Toute erreur interne est écrite dans le journal (l'application n'a pas de console).
    std::panic::set_hook(Box::new(|info| { log_line(&format!("ERREUR INTERNE : {info}")); }));
    let port: u16 = arg("--port").and_then(|p| p.parse().ok()).unwrap_or(8080);
    let host = arg("--host").unwrap_or_else(|| "127.0.0.1".into());
    let url = format!("http://{}:{port}/", if host == "0.0.0.0" { "localhost" } else { &host });
    let restarted = std::env::var_os("SILVERDOC_RESTARTED").is_some();
    let show = !restarted && !std::env::args().any(|a| a == "--sans-fenetre" || a == "--no-browser");
    // Après une mise à jour, l'ancienne version libère le port : on attend un peu.
    let mut listener = None;
    for _ in 0..if restarted { 40 } else { 1 } {
        match tokio::net::TcpListener::bind((host.as_str(), port)).await {
            Ok(l) => { listener = Some(l); break; }
            Err(_) => tokio::time::sleep(std::time::Duration::from_millis(250)).await,
        }
    }
    let Some(listener) = listener else {
        if restarted { fatal(&format!("le port {port} est resté occupé après la mise à jour. Relancez SilverDoc.")); }
        // Déjà lancé (ou port occupé) : on ouvre simplement la fenêtre sur l'instance existante.
        say!("SilverDoc est déjà lancé sur {url} : ouverture de la fenêtre.");
        if show { open_window(&url); }
        std::thread::sleep(std::time::Duration::from_secs(2));
        return Ok(());
    };
    let path = match arg("--db") { Some(p) => p, None => default_db_path().unwrap_or_else(|e| fatal(&e.to_string())) };
    let db = match db::open(&path) {
        Ok(d) => d,
        Err(e) => fatal(&e.to_string()),
    };
    db::seed(&db.lock().unwrap())?;
    if std::env::args().any(|a| a == "--retirer-comptes") {
        let c = db.lock().unwrap();
        db::backup(&c, &path, "avant-retrait-comptes")?;
        say!("Comptes retirés : {}. SilverDoc s'ouvre de nouveau sans mot de passe.", comptes::clear(&c)?);
    }
    corbeille::purge(&db.lock().unwrap())?;
    say!("SilverDoc {} (compilation {}) démarré : {url}  (base : {path})", env!("CARGO_PKG_VERSION"), update::BUILD);
    match export::find_browser() {
        Some(b) => say!("Export PDF via : {}", b.display()),
        None => say!("Aucun Edge/Chrome détecté : l'export PDF passera par l'impression du navigateur."),
    }
    if show { open_window(&url); }
    let ping = update::Windows::default();
    tokio::spawn(sauvegarde::surveiller(db.clone()));
    // Arrêt automatique quand plus aucune fenêtre n'est ouverte (comme une application normale).
    let local = host == "127.0.0.1" || host == "localhost";
    if local && !std::env::args().any(|a| a == "--sans-fenetre" || a == "--no-browser") {
        tokio::spawn(update::idle_watchdog(ping.clone(), db.clone()));
    }
    tokio::spawn(graph::keep_in_sync(db.clone()));
    let app = app(api::AppState { db, port, ping }, local);
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await?;
    Ok(())
}

/// Ouvre l'interface : dans sa propre fenêtre (mode application d'Edge ou de Chrome, sans
/// onglets ni barre d'adresse) si possible, sinon dans le navigateur par défaut.
fn open_window(url: &str) {
    let tab = std::env::args().any(|a| a == "--onglet");
    if !tab {
        if let Some(b) = export::find_browser() {
            if std::process::Command::new(b).arg(format!("--app={url}")).arg("--window-size=1440,920").spawn().is_ok() { return; }
        }
    }
    open_path(url);
}

/// Ouvre une adresse ou un fichier avec l'application par défaut du système.
pub fn open_path(target: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", target]).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_interface_is_allowed() {
        let ask = |host: &str, origin: Option<&str>, local: bool| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, host.parse().unwrap());
            if let Some(o) = origin { h.insert(header::ORIGIN, o.parse().unwrap()); }
            allowed(&h, local)
        };
        assert!(ask("127.0.0.1:8080", None, true) && ask("localhost:8080", Some("http://localhost:8080"), true));
        assert!(!ask("localhost:8080", Some("https://exemple.com"), true) && !ask("localhost:8080", Some("null"), true));
        // Nom de domaine étranger pointant vers ce poste
        assert!(!ask("piege.exemple.com:8080", None, true));
        // Ouvert volontairement au réseau : tout nom de machine, mais toujours depuis sa propre interface
        assert!(ask("serveur-doc:8080", Some("http://serveur-doc:8080"), false) && !ask("serveur-doc:8080", Some("http://autre"), false));
    }
}

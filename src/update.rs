//! Mise à jour intégrée : récupère la dernière version publiée dans la Release « latest »
//! du dépôt GitHub, remplace l'exécutable et redémarre. Les données ne sont pas touchées
//! (elles sont dans le dossier de données), et une sauvegarde est faite avant.
//!
//! Le dépôt étant privé, un jeton GitHub en lecture seule est demandé (stocké dans `settings`,
//! clé `update`, jamais renvoyé au navigateur).
use crate::api::{AppState, R, bad};
use axum::{Json, Router, extract::State, routing::{get, post}};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};
use std::io::Read;

pub const DEFAULT_REPO: &str = "Minatrose-ps/GED-ERP";
/// Numéro de compilation GitHub Actions (0 pour une compilation locale).
pub const BUILD: &str = match option_env!("GITHUB_RUN_NUMBER") { Some(b) => b, None => "0" };
pub const SHA: &str = match option_env!("GITHUB_SHA") { Some(s) => s, None => "" };

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/version", get(version))
        .route("/api/update/config", get(get_conf).put(put_conf))
        .route("/api/update/check", get(check))
        .route("/api/update/install", post(install))
        .route("/api/ping", post(ping))
        .route("/api/bye", post(bye))
        .route("/api/quit", post(quit))
}

fn build_no() -> u64 { BUILD.parse().unwrap_or(0) }

fn current() -> Value {
    json!({"version": env!("CARGO_PKG_VERSION"), "build": build_no(), "sha": &SHA[..SHA.len().min(7)], "platform": platform()})
}

/// Nom de la plateforme, tel qu'utilisé dans les fichiers de la Release.
fn platform() -> Option<&'static str> {
    if let Ok(p) = std::env::var("SILVERDOC_UPDATE_PLATFORM") { return Some(if p == "windows" { "windows" } else { "macos" }); }
    if cfg!(windows) { Some("windows") } else if cfg!(target_os = "macos") { Some("macos") } else { None }
}

fn load(c: &Connection) -> (String, String) {
    let v: Value = c.query_row("SELECT value FROM settings WHERE key='update'", [], |r| r.get::<_, String>(0)).optional().ok().flatten()
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    let repo = v["repo"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(DEFAULT_REPO).trim().to_string();
    (repo, v["token"].as_str().unwrap_or("").to_string())
}

async fn version() -> Json<Value> { Json(current()) }

async fn get_conf(State(s): State<AppState>) -> R<Json<Value>> {
    let (repo, token) = load(&s.db.lock().unwrap());
    Ok(Json(json!({"repo": repo, "has_token": !token.is_empty(), "current": current()})))
}

/// `token` absent : inchangé ; chaîne vide : supprimé.
async fn put_conf(State(s): State<AppState>, Json(b): Json<Value>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let (old_repo, old_token) = load(&c);
    let repo = b["repo"].as_str().map(|r| r.trim().trim_start_matches("https://github.com/").trim_end_matches('/').to_string()).unwrap_or(old_repo);
    if repo.split('/').count() != 2 { return Err(bad("Dépôt attendu sous la forme propriétaire/nom, ex. Minatrose-ps/GED-ERP")); }
    let token = match b.get("token") { Some(Value::String(t)) => t.trim().to_string(), _ => old_token };
    c.execute("INSERT INTO settings(key, value) VALUES ('update', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [json!({"repo": repo, "token": token}).to_string()])?;
    Ok(Json(json!({"ok": true})))
}

fn client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder().user_agent(concat!("SilverDoc/", env!("CARGO_PKG_VERSION"))).timeout(std::time::Duration::from_secs(300)).build()
}

fn auth(rb: reqwest::RequestBuilder, token: &str) -> reqwest::RequestBuilder {
    let rb = rb.header("X-GitHub-Api-Version", "2022-11-28");
    if token.is_empty() { rb } else { rb.bearer_auth(token) }
}

/// Message d'erreur complet (avec les causes : proxy, certificat…).
fn chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(c) = src { s.push_str(" : "); s.push_str(&c.to_string()); src = c.source(); }
    s
}

fn gh_err(status: reqwest::StatusCode, has_token: bool) -> crate::api::AppError {
    bad(match status.as_u16() {
        401 => "GitHub refuse le jeton (expiré ou mal copié). Recréez-en un et collez-le dans « Mises à jour ».".to_string(),
        403 => "GitHub refuse l'accès (jeton sans droit « Contents : lecture » sur le dépôt, ou limite atteinte).".to_string(),
        404 if !has_token => "Dépôt privé : collez un jeton GitHub en lecture seule dans « Mises à jour ».".to_string(),
        404 => "Release « latest » introuvable, ou le jeton n'a pas accès à ce dépôt.".to_string(),
        s => format!("GitHub a répondu {s}."),
    })
}

/// Lit la Release « latest » : numéro de compilation publié et identifiant du zip de cette plateforme.
async fn latest(repo: &str, token: &str) -> R<(Value, u64)> {
    let plat = platform().ok_or_else(|| bad("Mise à jour automatique disponible sur Mac et Windows uniquement."))?;
    let cl = client()?;
    let r = auth(cl.get(format!("https://api.github.com/repos/{repo}/releases/tags/latest")), token)
        .header("Accept", "application/vnd.github+json").send().await
        .map_err(|e| bad(format!("Impossible de joindre GitHub : {}", chain(&e))))?;
    if !r.status().is_success() { return Err(gh_err(r.status(), !token.is_empty())); }
    let rel: Value = r.json().await?;
    let assets = rel["assets"].as_array().cloned().unwrap_or_default();
    let find = |name: &str| assets.iter().find(|a| a["name"] == name).and_then(|a| a["id"].as_u64());
    let zip_id = find(&format!("SilverDoc-{plat}.zip")).ok_or_else(|| bad(format!("La Release ne contient pas SilverDoc-{plat}.zip.")))?;
    let info = match find(&format!("SilverDoc-{plat}.json")) {
        Some(id) => serde_json::from_slice::<Value>(&download(repo, token, id).await?).unwrap_or(Value::Null),
        None => Value::Null,
    };
    Ok((json!({"build": info["build"].as_u64().unwrap_or(0), "sha": info["sha"].as_str().unwrap_or("").chars().take(7).collect::<String>(), "date": info["date"]}), zip_id))
}

async fn download(repo: &str, token: &str, asset: u64) -> R<Vec<u8>> {
    // GitHub redirige vers un stockage externe ; reqwest retire l'en-tête Authorization en changeant d'hôte.
    let r = auth(client()?.get(format!("https://api.github.com/repos/{repo}/releases/assets/{asset}")), token)
        .header("Accept", "application/octet-stream").send().await
        .map_err(|e| bad(format!("Téléchargement impossible : {}", chain(&e))))?;
    if !r.status().is_success() { return Err(gh_err(r.status(), !token.is_empty())); }
    Ok(r.bytes().await?.to_vec())
}

async fn check(State(s): State<AppState>) -> R<Json<Value>> {
    let (repo, token) = load(&s.db.lock().unwrap());
    let (latest, _) = latest(&repo, &token).await?;
    let lb = latest["build"].as_u64().unwrap_or(0);
    Ok(Json(json!({"current": current(), "latest": latest, "available": lb > build_no()})))
}

/// Extrait l'exécutable du zip publié (Windows : silverdoc.exe, Mac : SilverDoc/silverdoc).
fn extract_exe(zip: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let name = f.name()?.rsplit('/').next().unwrap_or("").to_string();
        if name == "silverdoc.exe" || name == "silverdoc" {
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            return Ok(buf);
        }
    }
    anyhow::bail!("exécutable introuvable dans le zip")
}

async fn install(State(s): State<AppState>) -> R<Json<Value>> {
    let (repo, token) = load(&s.db.lock().unwrap());
    // SILVERDOC_UPDATE_FROM_FILE : zip local (essais), à la place de GitHub.
    let (latest, zip) = match std::env::var("SILVERDOC_UPDATE_FROM_FILE") {
        Ok(f) => (json!({"build": 999999}), std::fs::read(f)?),
        Err(_) => { let (l, id) = latest(&repo, &token).await?; (l, download(&repo, &token, id).await?) }
    };
    let exe = extract_exe(&zip).map_err(|e| bad(format!("Archive invalide : {e}")))?;
    if exe.len() < 1_000_000 { return Err(bad("Archive invalide : exécutable trop petit")); }
    // Sauvegarde de la base avant de changer de version.
    let backup = {
        let c = s.db.lock().unwrap();
        let path: String = c.query_row("SELECT file FROM pragma_database_list WHERE name='main'", [], |r| r.get(0))?;
        let b = crate::db::backup(&c, &path, "avant-mise-a-jour")?;
        let _ = c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
        b
    };
    if std::env::var("SILVERDOC_UPDATE_DRYRUN").is_ok() {
        return Ok(Json(json!({"ok": true, "dry_run": true, "bytes": exe.len(), "backup": backup, "latest": latest})));
    }
    // Mac : l'application installée est un paquet SilverDoc.app, remplacé en entier.
    let exe_path = crate::EXE.get().cloned().unwrap_or_default();
    if let Some(app) = exe_path.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")) {
        if zip_has_app(&zip) {
            replace_bundle(&zip, app).map_err(|e| bad(format!("Remplacement de l'application impossible : {e}")))?;
            crate::say!("Mise à jour installée (compilation {}). Redémarrage…", latest["build"]);
            tokio::spawn(async { tokio::time::sleep(std::time::Duration::from_millis(600)).await; restart(); });
            return Ok(Json(json!({"ok": true, "backup": backup, "latest": latest})));
        }
    }
    let tmp = std::env::temp_dir().join(format!("silverdoc-maj-{}", std::process::id()));
    std::fs::write(&tmp, &exe)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    self_replace::self_replace(&tmp).map_err(|e| bad(format!("Remplacement du programme impossible : {e}")))?;
    let _ = std::fs::remove_file(&tmp);
    crate::say!("Mise à jour installée (compilation {}). Redémarrage…", latest["build"]);
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        restart();
    });
    Ok(Json(json!({"ok": true, "backup": backup, "latest": latest})))
}

fn zip_has_app(zip: &[u8]) -> bool {
    zip::ZipArchive::new(std::io::Cursor::new(zip)).is_ok_and(|z| z.file_names().any(|n| n.is_ok_and(|n| n.split('/').next().is_some_and(|f| f.ends_with(".app")))))
}

/// Décompresse le SilverDoc.app du zip à côté de l'application en place, puis échange les deux dossiers.
fn replace_bundle(zip: &[u8], app: &std::path::Path) -> anyhow::Result<()> {
    let parent = app.parent().ok_or_else(|| anyhow::anyhow!("dossier parent introuvable"))?;
    let pid = std::process::id();
    let tmp = parent.join(format!(".SilverDoc-maj-{pid}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip))?;
    let mut new_app = None;
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let Some(rel) = f.enclosed_name() else { continue };
        let Some(first) = rel.components().next() else { continue };
        if !first.as_os_str().to_string_lossy().ends_with(".app") { continue; }
        new_app.get_or_insert_with(|| tmp.join(first.as_os_str()));
        let out = tmp.join(&rel);
        if f.is_dir() { std::fs::create_dir_all(&out)?; continue; }
        if let Some(d) = out.parent() { std::fs::create_dir_all(d)?; }
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        std::fs::write(&out, &buf)?;
        #[cfg(unix)]
        if let Some(mode) = f.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o7777))?;
        }
    }
    let new_app = new_app.ok_or_else(|| anyhow::anyhow!("pas de .app dans le zip"))?;
    let old = parent.join(format!(".SilverDoc-ancienne-{pid}.app"));
    std::fs::rename(app, &old)?;
    if let Err(e) = std::fs::rename(&new_app, app) {
        let _ = std::fs::rename(&old, app);
        return Err(e.into());
    }
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

/// Relance le programme (nouvelle version) avec les mêmes arguments.
fn restart() {
    let exe = crate::EXE.get().cloned().or_else(|| std::env::current_exe().ok()).expect("chemin du programme");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut cmd = std::process::Command::new(&exe);
    cmd.args(&args).env("SILVERDOC_RESTARTED", "1");
    #[cfg(unix)]
    {
        // Même processus (la fenêtre Terminal reste attachée) ; le port est libéré par exec.
        use std::os::unix::process::CommandExt;
        let e = cmd.exec();
        crate::say!("Redémarrage impossible : {e}. Relancez SilverDoc.");
        std::process::exit(1);
    }
    #[cfg(not(unix))]
    {
        match cmd.spawn() {
            Ok(_) => std::process::exit(0),
            Err(e) => { crate::say!("Redémarrage impossible : {e}. Relancez SilverDoc."); std::process::exit(1) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extracts_exe_from_zip() {
        use std::io::Write;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let o: zip::write::SimpleFileOptions = Default::default();
            w.start_file("SilverDoc/LISEZMOI.txt", o).unwrap(); w.write_all(b"x").unwrap();
            w.start_file("SilverDoc/silverdoc", o).unwrap(); w.write_all(b"BINARY").unwrap();
            w.finish().unwrap();
        }
        assert_eq!(extract_exe(&buf.into_inner()).unwrap(), b"BINARY");
    }

    #[cfg(unix)]
    #[test]
    fn swaps_app_bundle() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let x: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
            w.add_directory("SilverDoc.app/", x).unwrap();
            w.start_file("SilverDoc.app/Contents/MacOS/silverdoc", x).unwrap(); w.write_all(b"NEW").unwrap();
            w.start_file("SilverDoc.app/Contents/Info.plist", zip::write::SimpleFileOptions::default()).unwrap(); w.write_all(b"plist").unwrap();
            w.finish().unwrap();
        }
        let zip = buf.into_inner();
        assert!(zip_has_app(&zip));
        let dir = std::env::temp_dir().join(format!("sd-bundle-{}", std::process::id()));
        let app = dir.join("SilverDoc.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(app.join("Contents/MacOS/silverdoc"), b"OLD").unwrap();
        std::fs::write(app.join("Contents/vieux.txt"), b"x").unwrap();
        replace_bundle(&zip, &app).unwrap();
        let exe = app.join("Contents/MacOS/silverdoc");
        assert_eq!(std::fs::read(&exe).unwrap(), b"NEW");
        assert_eq!(std::fs::metadata(&exe).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(!app.join("Contents/vieux.txt").exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "dossiers temporaires nettoyés");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

/// Fenêtres ouvertes (identifiant → dernier signe de vie) et heure du dernier « au revoir ».
#[derive(Clone, Default)]
pub struct Windows(std::sync::Arc<std::sync::Mutex<(std::collections::HashMap<String, u64>, u64)>>);

#[derive(serde::Deserialize, Default)]
struct WinId { #[serde(default)] id: String }

async fn ping(State(s): State<AppState>, body: Option<Json<WinId>>) -> Json<Value> {
    let id = body.map(|b| b.0.id).unwrap_or_default();
    s.ping.0.lock().unwrap().0.insert(id, now());
    Json(json!({"ok": true}))
}

/// Envoyé par une fenêtre qui se ferme (ou se recharge : elle renverra un signe de vie aussitôt).
async fn bye(State(s): State<AppState>, body: String) -> Json<Value> {
    let id = serde_json::from_str::<WinId>(&body).map(|w| w.id).unwrap_or_default();
    let mut g = s.ping.0.lock().unwrap();
    g.0.remove(&id);
    g.1 = now();
    Json(json!({"ok": true}))
}

fn shutdown(db: &crate::db::Db) -> ! {
    if let Ok(c) = db.lock() { let _ = c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)"); }
    crate::say!("SilverDoc arrêté.");
    std::process::exit(0)
}

async fn quit(State(s): State<AppState>) -> Json<Value> {
    let db = s.db.clone();
    tokio::spawn(async move { tokio::time::sleep(std::time::Duration::from_millis(400)).await; shutdown(&db) });
    Json(json!({"ok": true}))
}

/// Les fenêtres ouvertes envoient un signe de vie toutes les 20 s et un « au revoir » en se fermant.
/// SilverDoc s'arrête quelques secondes après la fermeture de la dernière fenêtre, ou après 4 min
/// sans nouvelles (fenêtre plantée). Une mise en veille de l'ordinateur ne compte pas.
pub async fn idle_watchdog(win: Windows, db: crate::db::Db) {
    const STALE: u64 = 240;
    const AFTER_BYE: u64 = 8;
    let mut last_tick = now();
    let mut seen = false;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        let t = now();
        let mut g = win.0.lock().unwrap();
        if t.saturating_sub(last_tick) > 60 { for v in g.0.values_mut() { *v = t; } } // retour de veille
        last_tick = t;
        g.0.retain(|_, p| t.saturating_sub(*p) <= STALE);
        if !g.0.is_empty() { seen = true; continue; }
        let bye = g.1;
        drop(g);
        if seen && (bye == 0 || t.saturating_sub(bye) >= AFTER_BYE) {
            crate::say!("Plus aucune fenêtre ouverte : arrêt de SilverDoc.");
            shutdown(&db);
        }
    }
}

//! Comptes et mots de passe (facultatifs). Tant qu'aucun compte n'existe, SilverDoc s'utilise comme avant,
//! mais seulement depuis le poste où il tourne. Dès qu'un compte existe, il faut se connecter.
//!
//! - Rôles : lecteur (consulte et exporte), éditeur (modifie la documentation), admin (comptes, mises à jour, nettoyage…).
//! - Les mots de passe ne sont gardés que sous forme d'empreinte argon2id, les jetons de session sous forme d'empreinte SHA-256.
//! - Le nom inscrit dans l'historique vient alors de la session, plus du nom saisi sur le poste.
use crate::api::{AppError, AppState, R, bad, not_found};
use argon2::{Argon2, password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash}};
use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, put},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/session", get(session).post(login).put(change_password).delete(logout))
        .route("/api/accounts", get(list).post(create).delete(disable_all))
        .route("/api/accounts/{id}", put(update).delete(remove))
}

const COOKIE: &str = "silverdoc_session";
const RENDER_COOKIE: &str = "silverdoc_rendu";
const SESSION_DAYS: i64 = 30;
const MIN_LEN: usize = 8;

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
enum Role { Reader, Editor, Admin }
impl Role {
    fn parse(s: &str) -> Option<Role> { Some(match s { "lecteur" => Role::Reader, "editeur" => Role::Editor, "admin" => Role::Admin, _ => return None }) }
}

fn random_token() -> R<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| bad(format!("Générateur aléatoire indisponible : {e}")))?;
    Ok(hex(&b))
}
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn digest(token: &str) -> String { hex(&Sha256::digest(token.as_bytes())) }

/// Calcul volontairement lent : jamais fait en gardant la base occupée.
async fn hash_password(p: String) -> R<String> {
    if p.chars().count() < MIN_LEN { return Err(bad(format!("Le mot de passe doit avoir au moins {MIN_LEN} caractères"))); }
    tokio::task::spawn_blocking(move || Argon2::default().hash_password(p.as_bytes()).map(|h| h.to_string()).map_err(|e| bad(format!("Mot de passe refusé : {e}")))).await?
}
async fn verify_password(p: String, hash: String) -> R<bool> {
    Ok(tokio::task::spawn_blocking(move || PasswordHash::new(&hash).is_ok_and(|h| Argon2::default().verify_password(p.as_bytes(), &h).is_ok())).await?)
}

fn cookie(h: &HeaderMap, name: &str) -> Option<String> {
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| c.trim().strip_prefix(name)?.strip_prefix('=').map(String::from))
}

fn any_account(c: &Connection) -> rusqlite::Result<bool> { c.prepare_cached("SELECT 1 FROM users")?.exists([]) }

struct User { id: i64, name: String, role: Role }

/// Compte de la session, si elle est encore valable (30 jours sans visite au plus).
fn user_of_session(c: &Connection, h: &HeaderMap) -> R<Option<User>> {
    let Some(t) = cookie(h, COOKIE).map(|t| digest(&t)) else { return Ok(None) };
    let row: Option<(i64, String, String, bool)> = c.prepare_cached(
        "SELECT u.id, u.name, u.role, s.seen_at < datetime('now','-1 hour') FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.token=?1 AND u.active=1 AND s.seen_at > datetime('now', ?2)",
    )?.query_row(params![t, format!("-{SESSION_DAYS} days")], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
    let Some((id, name, role, stale)) = row else { return Ok(None) };
    if stale { c.execute("UPDATE sessions SET seen_at=datetime('now') WHERE token=?1", [t])?; }
    Ok(Some(User { id, name, role: Role::parse(&role).unwrap_or(Role::Reader) }))
}

/// La demande vient-elle du poste où tourne SilverDoc ? Derrière un serveur relais, elle vient d'ailleurs.
fn is_local(req_ext: Option<&ConnectInfo<SocketAddr>>, h: &HeaderMap) -> bool {
    req_ext.is_none_or(|c| c.0.ip().to_canonical().is_loopback()) && !h.contains_key("x-forwarded-for") && !h.contains_key("forwarded")
}

/// Rôle nécessaire pour une demande. None : ouverte à tous (connexion, version, signe de vie).
fn needed(m: &Method, path: &str) -> Option<Role> {
    let read = m == Method::GET || m == Method::HEAD;
    let under = |p: &str| path == p || path.strip_prefix(p).is_some_and(|r| r.starts_with('/'));
    if ["/api/session", "/api/version", "/api/ping", "/api/bye"].contains(&path) { return None; }
    if under("/api/accounts") { return Some(Role::Admin); }
    // Réglages techniques, effacements définitifs et arrêt : réservés à l'administrateur
    if !read && (["/api/update", "/api/backup", "/api/cleanup", "/api/m365", "/api/quit"].iter().any(|p| under(p)) || (under("/api/trash") && m == Method::DELETE)) { return Some(Role::Admin); }
    Some(if read { Role::Reader } else { Role::Editor })
}

/// Actions qui agissent sur l'écran du poste où tourne SilverDoc (ouvrir Word, choisir un dossier).
fn on_this_pc(path: &str) -> bool { path.starts_with("/api/fs/") }

fn refuse(code: StatusCode, msg: &str, extra: Value) -> Response {
    let mut v = json!({"error": msg});
    if let (Some(a), Some(b)) = (v.as_object_mut(), extra.as_object()) { a.extend(b.clone()); }
    (code, Json(v)).into_response()
}

/// Contrôle d'accès de toutes les adresses /api/.
pub async fn guard(State(s): State<AppState>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    if !path.starts_with("/api/") { return next.run(req).await; }
    let local = is_local(req.extensions().get::<ConnectInfo<SocketAddr>>(), req.headers());
    let who = {
        let c = s.db.lock().unwrap();
        match any_account(&c) {
            Ok(false) => None,
            Ok(true) => Some(match user_of_session(&c, req.headers()) { Ok(u) => u, Err(e) => return e.into_response() }),
            Err(e) => return AppError::from(e).into_response(),
        }
    };
    let Some(role) = needed(req.method(), &path) else { return next.run(req).await };
    if on_this_pc(&path) && !local { return refuse(StatusCode::BAD_REQUEST, "Cette action s'ouvre sur le poste où SilverDoc est installé : faites-la depuis ce poste.", json!({})); }
    match who {
        // Aucun compte : usage sur un seul poste, sans mot de passe
        None if local => next.run(req).await,
        None => refuse(StatusCode::FORBIDDEN, "SilverDoc est ouvert au réseau mais n'a pas encore de compte. Créez-en un depuis le poste où il est installé (Réglages › Comptes).", json!({"setup": true})),
        Some(None) => {
            // Navigateur invisible lancé par SilverDoc pour produire un PDF : lecture seule, le temps de l'export
            if req.method() == Method::GET && cookie(req.headers(), RENDER_COOKIE).is_some_and(|k| RENDERS.lock().is_ok_and(|r| r.contains(&k))) { return next.run(req).await; }
            refuse(StatusCode::UNAUTHORIZED, "Connectez-vous pour continuer.", json!({"login": true}))
        }
        Some(Some(u)) if u.role >= role || (path == "/api/quit" && local) => {
            // Le nom vient du compte, quel que soit celui envoyé par le navigateur
            let name: String = u.name.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
            if let Ok(v) = HeaderValue::from_str(&name) { req.headers_mut().insert("x-silverdoc-user", v); }
            next.run(req).await
        }
        Some(Some(_)) => refuse(StatusCode::FORBIDDEN, if role == Role::Admin { "Réservé aux administrateurs de SilverDoc." } else { "Votre compte permet de consulter la documentation, pas de la modifier." }, json!({})),
    }
}

// ---------- Rendu PDF ----------

static RENDERS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

/// Accès en lecture donné au navigateur invisible pendant un export PDF, retiré dès qu'il est fini.
pub struct RenderKey(String);
impl RenderKey {
    pub fn new() -> R<RenderKey> {
        let k = random_token()?;
        if let Ok(mut r) = RENDERS.lock() { r.insert(k.clone()); }
        Ok(RenderKey(k))
    }
    pub fn as_str(&self) -> &str { &self.0 }
}
impl Drop for RenderKey { fn drop(&mut self) { if let Ok(mut r) = RENDERS.lock() { r.remove(&self.0); } } }

/// Page d'impression : la clé reçue dans l'adresse devient un cookie, envoyé avec chaque demande de la page.
pub fn render_cookie(query: Option<&str>) -> Option<HeaderValue> {
    let k = query?.split('&').find_map(|p| p.strip_prefix("cle="))?;
    if !RENDERS.lock().ok()?.contains(k) { return None; }
    HeaderValue::from_str(&format!("{RENDER_COOKIE}={k}; Path=/; HttpOnly; SameSite=Strict")).ok()
}

// ---------- Connexion ----------

/// Essais ratés par nom : au-delà de cinq, il faut patienter une minute.
static FAILS: LazyLock<Mutex<HashMap<String, (u32, Instant)>>> = LazyLock::new(Mutex::default);
const PAUSE: Duration = Duration::from_secs(60);

fn session_cookie(token: &str, days: i64) -> Result<HeaderValue, AppError> {
    Ok(HeaderValue::from_str(&format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}", days * 86400))?)
}

fn role_name(r: Role) -> &'static str { match r { Role::Reader => "lecteur", Role::Editor => "editeur", Role::Admin => "admin" } }

async fn session(State(s): State<AppState>, info: Option<axum::Extension<ConnectInfo<SocketAddr>>>, h: HeaderMap) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let user = user_of_session(&c, &h)?.map(|u| json!({"id": u.id, "name": u.name, "role": role_name(u.role)}));
    Ok(Json(json!({"accounts": any_account(&c)?, "user": user, "local": is_local(info.as_ref().map(|e| &e.0), &h)})))
}

#[derive(Deserialize)]
struct LoginIn { name: String, password: String }

fn open_session(c: &Connection, user: i64) -> R<String> {
    let token = random_token()?;
    c.execute("DELETE FROM sessions WHERE seen_at < datetime('now', ?1)", [format!("-{SESSION_DAYS} days")])?;
    c.execute("INSERT INTO sessions(token, user_id) VALUES (?1, ?2)", params![digest(&token), user])?;
    c.execute("UPDATE users SET last_login=datetime('now') WHERE id=?1", [user])?;
    Ok(token)
}

async fn login(State(s): State<AppState>, Json(b): Json<LoginIn>) -> R<Response> {
    let name = b.name.trim().to_string();
    let k = crate::db::fold(&name);
    let fails = |f: &dyn Fn(&mut HashMap<String, (u32, Instant)>) -> bool| FAILS.lock().is_ok_and(|mut m| { m.retain(|_, v| v.1.elapsed() < PAUSE); f(&mut m) });
    if fails(&|m| m.get(&k).is_some_and(|v| v.0 >= 5)) { return Err(AppError(StatusCode::TOO_MANY_REQUESTS, "Trop d'essais : patientez une minute.".into())); }
    let found: Option<(i64, String)> = s.db.lock().unwrap().query_row("SELECT id, password FROM users WHERE name=?1 AND active=1", [&name], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    // Compte inconnu : même temps de réponse, on ne peut pas deviner quels noms existent
    static DUMMY: LazyLock<String> = LazyLock::new(|| Argon2::default().hash_password(b"aucun compte").map(|h| h.to_string()).unwrap_or_default());
    let hash = match &found { Some((_, h)) => h.clone(), None => tokio::task::spawn_blocking(|| DUMMY.clone()).await? };
    let good = verify_password(b.password, hash).await?;
    let Some((id, _)) = found.filter(|_| good) else {
        fails(&|m| { let v = m.entry(k.clone()).or_insert((0, Instant::now())); *v = (v.0 + 1, Instant::now()); true });
        return Err(AppError(StatusCode::UNAUTHORIZED, "Nom ou mot de passe incorrect.".into()));
    };
    fails(&|m| m.remove(&k).is_some());
    let token = open_session(&s.db.lock().unwrap(), id)?;
    Ok(([(header::SET_COOKIE, session_cookie(&token, SESSION_DAYS)?)], Json(json!({"ok": true}))).into_response())
}

async fn logout(State(s): State<AppState>, h: HeaderMap) -> R<Response> {
    if let Some(t) = cookie(&h, COOKIE) { s.db.lock().unwrap().execute("DELETE FROM sessions WHERE token=?1", [digest(&t)])?; }
    Ok(([(header::SET_COOKIE, session_cookie("", 0)?)], Json(json!({"ok": true}))).into_response())
}

#[derive(Deserialize)]
struct PasswordIn { old: String, new: String }

/// Chacun change son mot de passe ; ses autres postes sont déconnectés.
async fn change_password(State(s): State<AppState>, h: HeaderMap, Json(b): Json<PasswordIn>) -> R<Json<Value>> {
    let (id, hash): (i64, String) = {
        let c = s.db.lock().unwrap();
        let u = user_of_session(&c, &h)?.ok_or_else(|| AppError(StatusCode::UNAUTHORIZED, "Connectez-vous pour continuer.".into()))?;
        (u.id, c.query_row("SELECT password FROM users WHERE id=?1", [u.id], |r| r.get(0))?)
    };
    if !verify_password(b.old, hash).await? { return Err(bad("Le mot de passe actuel est incorrect")); }
    let new = hash_password(b.new).await?;
    let c = s.db.lock().unwrap();
    c.execute("UPDATE users SET password=?1 WHERE id=?2", params![new, id])?;
    c.execute("DELETE FROM sessions WHERE user_id=?1 AND token<>?2", params![id, digest(&cookie(&h, COOKIE).unwrap_or_default())])?;
    Ok(Json(json!({"ok": true})))
}

// ---------- Gestion des comptes (administrateur) ----------

async fn list(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let rows: Vec<Value> = c.prepare("SELECT id, name, role, active, created_at, last_login FROM users ORDER BY name COLLATE NOCASE")?
        .query_map([], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "role": r.get::<_, String>(2)?, "active": r.get::<_, bool>(3)?, "created_at": r.get::<_, String>(4)?, "last_login": r.get::<_, String>(5)?})))?
        .collect::<Result<_, _>>()?;
    Ok(Json(json!(rows)))
}

#[derive(Deserialize)]
struct AccountIn {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    active: Option<bool>,
}

/// Le premier compte est toujours administrateur, et ouvre sa session tout de suite.
async fn create(State(s): State<AppState>, Json(b): Json<AccountIn>) -> R<Response> {
    let name: String = b.name.unwrap_or_default().trim().chars().take(60).collect();
    if name.is_empty() { return Err(bad("Nom obligatoire")); }
    let role = b.role.unwrap_or_else(|| "lecteur".into());
    if Role::parse(&role).is_none() { return Err(bad("Rôle inconnu")); }
    let hash = hash_password(b.password.unwrap_or_default()).await?;
    let c = s.db.lock().unwrap();
    let first = !any_account(&c)?;
    if c.prepare("SELECT 1 FROM users WHERE name=?1")?.exists([&name])? { return Err(bad(format!("Le compte « {name} » existe déjà"))); }
    c.execute("INSERT INTO users(name, password, role) VALUES (?1, ?2, ?3)", params![name, hash, if first { "admin" } else { &role }])?;
    let id = c.last_insert_rowid();
    crate::say!("Compte « {name} » créé");
    let body = Json(json!({"id": id, "first": first}));
    if !first { return Ok(body.into_response()); }
    Ok(([(header::SET_COOKIE, session_cookie(&open_session(&c, id)?, SESSION_DAYS)?)], body).into_response())
}

/// Il reste toujours un administrateur actif, sinon plus personne ne pourrait gérer les comptes.
fn keeps_admin(c: &Connection, without: i64) -> R<()> {
    if c.prepare("SELECT 1 FROM users WHERE role='admin' AND active=1 AND id<>?1")?.exists([without])? { Ok(()) } else { Err(bad("Il doit rester au moins un administrateur actif")) }
}

async fn update(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<AccountIn>) -> R<Json<Value>> {
    if b.role.as_deref().is_some_and(|r| Role::parse(r).is_none()) { return Err(bad("Rôle inconnu")); }
    let hash = match b.password { Some(p) => Some(hash_password(p).await?), None => None };
    let c = s.db.lock().unwrap();
    if !c.prepare("SELECT 1 FROM users WHERE id=?1")?.exists([id])? { return Err(not_found()); }
    if b.role.as_deref().is_some_and(|r| r != "admin") || b.active == Some(false) { keeps_admin(&c, id)?; }
    c.execute("UPDATE users SET role=COALESCE(?1, role), active=COALESCE(?2, active), password=COALESCE(?3, password) WHERE id=?4", params![b.role, b.active, hash, id])?;
    // Compte coupé ou mot de passe remplacé : ses sessions ouvertes s'arrêtent
    if b.active == Some(false) || hash.is_some() { c.execute("DELETE FROM sessions WHERE user_id=?1", [id])?; }
    Ok(Json(json!({"ok": true})))
}

async fn remove(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    keeps_admin(&c, id)?;
    if c.execute("DELETE FROM users WHERE id=?1", [id])? == 0 { return Err(not_found()); }
    Ok(Json(json!({"ok": true})))
}

/// Retire tous les comptes : SilverDoc redevient accessible sans mot de passe, sur son poste uniquement.
async fn disable_all(State(s): State<AppState>) -> R<Json<Value>> {
    let n = clear(&s.db.lock().unwrap())?;
    Ok(Json(json!({"deleted": n})))
}

pub fn clear(c: &Connection) -> rusqlite::Result<usize> { c.execute("DELETE FROM users", []) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_role_reaches_only_its_part() {
        let need = |m: Method, p: &str| needed(&m, p);
        assert_eq!(need(Method::POST, "/api/session"), None);
        assert_eq!(need(Method::GET, "/api/pages/3"), Some(Role::Reader));
        assert_eq!(need(Method::GET, "/api/accounts"), Some(Role::Admin));
        assert_eq!(need(Method::PUT, "/api/pages/3"), Some(Role::Editor));
        assert_eq!(need(Method::POST, "/api/trash/3/restore"), Some(Role::Editor));
        for (m, p) in [(Method::DELETE, "/api/trash/3"), (Method::DELETE, "/api/trash"), (Method::POST, "/api/cleanup"), (Method::POST, "/api/update/install"), (Method::PUT, "/api/backup"), (Method::POST, "/api/backup/restore"), (Method::POST, "/api/quit")] {
            assert_eq!(need(m, p), Some(Role::Admin), "{p}");
        }
        assert!(Role::Reader < Role::Editor && Role::Editor < Role::Admin);
    }

    #[test]
    fn who_is_on_this_machine() {
        let from = |ip: &str| ConnectInfo::<SocketAddr>(format!("{ip}:5000").parse().unwrap());
        let mut h = HeaderMap::new();
        assert!(is_local(Some(&from("127.0.0.1")), &h) && is_local(Some(&from("[::ffff:127.0.0.1]")), &h) && !is_local(Some(&from("10.0.0.5")), &h));
        h.insert("x-forwarded-for", "10.0.0.5".parse().unwrap());
        assert!(!is_local(Some(&from("127.0.0.1")), &h));
    }

    /// Serveur réel sur un port libre, et navigateur simulé.
    struct Site { url: String, http: reqwest::Client, db: crate::db::Db }
    impl Site {
        async fn open() -> Site {
            let db = crate::db::open_memory().unwrap();
            crate::db::seed(&db.lock().unwrap()).unwrap();
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}", l.local_addr().unwrap());
            let app = crate::app(AppState { db: db.clone(), port: 0, ping: Default::default() }, false);
            tokio::spawn(async move { axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>()).await });
            Site { url, http: reqwest::Client::builder().no_proxy().build().unwrap(), db }
        }
        async fn ask(&self, m: Method, path: &str, who: &str, body: Value) -> (u16, Value, String) {
            let mut r = self.http.request(m, format!("{}{path}", self.url)).header("cookie", who).header("x-silverdoc-user", "Usurpateur");
            if !body.is_null() { r = r.json(&body); }
            let r = r.send().await.unwrap();
            let c = r.headers().get("set-cookie").and_then(|v| v.to_str().ok()).and_then(|v| v.split(';').next()).unwrap_or("").to_string();
            (r.status().as_u16(), r.json().await.unwrap_or(Value::Null), c)
        }
        async fn login(&self, name: &str, password: &str) -> (u16, String) { let r = self.ask(Method::POST, "/api/session", "", json!({"name": name, "password": password})).await; (r.0, r.2) }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn accounts_protect_everything() {
        let s = Site::open().await;
        let (get, post, put_, del) = (Method::GET, Method::POST, Method::PUT, Method::DELETE);
        // Sans compte : tout est ouvert sur ce poste, rien depuis un autre
        assert_eq!(s.ask(get.clone(), "/api/spaces", "", Value::Null).await.0, 200);
        let far = s.http.get(format!("{}/api/spaces", s.url)).header("x-forwarded-for", "10.0.0.5").send().await.unwrap();
        assert_eq!(far.status(), 403);
        // Premier compte : administrateur même s'il demande autre chose
        assert_eq!(s.ask(post.clone(), "/api/accounts", "", json!({"name": "Nico", "password": "court"})).await.0, 400);
        let (code, _, admin) = s.ask(post.clone(), "/api/accounts", "", json!({"name": "Nico é", "password": "motdepasse1", "role": "lecteur"})).await;
        assert!(code == 200 && admin.starts_with("silverdoc_session="));
        for p in ["/api/spaces", "/api/pages/1", "/api/images/1", "/api/accounts", "/api/export/page/1/docx"] { assert_eq!(s.ask(get.clone(), p, "", Value::Null).await.0, 401, "{p}"); }
        assert_eq!(s.ask(get.clone(), "/api/spaces", "silverdoc_session=faux", Value::Null).await.0, 401);
        assert_eq!(s.ask(get.clone(), "/api/version", "", Value::Null).await.0, 200);
        for (n, r) in [("Marie", "editeur"), ("Paul", "lecteur")] { assert_eq!(s.ask(post.clone(), "/api/accounts", &admin, json!({"name": n, "password": "motdepasse2", "role": r})).await.0, 200); }
        let (_, marie) = s.login("marie", "motdepasse2").await;
        let (_, paul) = s.login("Paul", "motdepasse2").await;
        // Le nom de l'historique vient du compte
        let page = json!({"title": "P", "space_id": 1});
        let id = s.ask(post.clone(), "/api/pages", &admin, page.clone()).await.1["id"].as_i64().unwrap();
        assert_eq!(s.ask(get.clone(), &format!("/api/pages/{id}"), &paul, Value::Null).await.1["created_by"], "Nico é");
        assert_eq!(s.ask(post.clone(), "/api/pages", &marie, page.clone()).await.0, 200);
        assert_eq!(s.ask(post.clone(), "/api/pages", &paul, page).await.0, 403);
        assert_eq!(s.ask(get.clone(), "/api/accounts", &marie, Value::Null).await.0, 403);
        assert_eq!(s.ask(post.clone(), "/api/cleanup", &marie, Value::Null).await.0, 403);
        // Il reste toujours un administrateur
        assert_eq!(s.ask(put_.clone(), "/api/accounts/1", &admin, json!({"role": "lecteur"})).await.0, 400);
        assert_eq!(s.ask(del.clone(), "/api/accounts/1", &admin, Value::Null).await.0, 400);
        // Compte coupé, mot de passe changé, déconnexion : les sessions tombent
        assert_eq!(s.ask(put_.clone(), "/api/accounts/2", &admin, json!({"active": false})).await.0, 200);
        assert_eq!(s.ask(get.clone(), "/api/spaces", &marie, Value::Null).await.0, 401);
        assert_eq!(s.login("Marie", "motdepasse2").await.0, 401);
        assert_eq!(s.ask(put_.clone(), "/api/session", &paul, json!({"old": "faux", "new": "motdepasse3"})).await.0, 400);
        assert_eq!(s.ask(put_, "/api/session", &paul, json!({"old": "motdepasse2", "new": "motdepasse3"})).await.0, 200);
        assert_eq!(s.ask(del.clone(), "/api/session", &paul, Value::Null).await.0, 200);
        assert_eq!(s.ask(get.clone(), "/api/spaces", &paul, Value::Null).await.0, 401);
        // Aucun secret dans la base
        let (pw, tok): (String, String) = s.db.lock().unwrap().query_row("SELECT password, (SELECT token FROM sessions WHERE user_id=1) FROM users WHERE id=1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert!(pw.starts_with("$argon2id$") && !admin.contains(&tok));
        // Export PDF : lecture seule, et seulement pendant l'export
        let k = RenderKey::new().unwrap();
        let r = s.http.get(format!("{}/print.html?cle={}", s.url, k.as_str())).send().await.unwrap();
        let c = r.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string();
        assert_eq!(s.ask(get.clone(), "/api/spaces", &c, Value::Null).await.0, 200);
        assert_eq!(s.ask(post, "/api/pages", &c, json!({"title": "X", "space_id": 1})).await.0, 401);
        drop(k);
        assert_eq!(s.ask(get.clone(), "/api/spaces", &c, Value::Null).await.0, 401);
        // Trop d'essais ratés, puis retour sans comptes
        for _ in 0..5 { assert_eq!(s.login("Nico é", "non").await.0, 401); }
        assert_eq!(s.login("Nico é", "motdepasse1").await.0, 429);
        assert_eq!(s.ask(del, "/api/accounts", &admin, Value::Null).await.0, 200);
        assert_eq!(s.ask(get, "/api/spaces", "", Value::Null).await.0, 200);
    }
}

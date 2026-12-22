//! Microsoft 365 (facultatif) : un espace projet relié directement à un dossier Teams / SharePoint,
//! sans passer par le client OneDrive du poste.
//!
//! Le dossier distant est recopié dans un dossier local, qui devient le dossier du projet : tout le reste
//! de SilverDoc travaille sur des fichiers, comme avec OneDrive. La synchronisation va dans les deux sens.
//! Règles : rien n'est jamais supprimé dans Teams ; un fichier modifié des deux côtés est gardé en double ;
//! un fichier supprimé dans Teams est mis de côté dans « .corbeille » du dossier local.
//!
//! L'état de la synchronisation est dans le dossier local (`.silverdoc-sync.json`), le jeton de connexion dans
//! le dossier de données (`m365-jeton.json`) : ni l'un ni l'autre n'est dans la base ni dans ses sauvegardes.
use crate::api::{AppState, R, bad, not_found};
use axum::{Json, Router, extract::{Path, State}, routing::{get, post}};
use base64::Engine;
use reqwest::Method;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path as FsPath, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/m365", get(overview).put(configure))
        .route("/api/m365/login", post(login).delete(logout))
        .route("/api/m365/spaces/{id}", post(link).delete(unlink))
        .route("/api/m365/spaces/{id}/sync", post(sync_now))
}

const SCOPE: &str = "offline_access Files.ReadWrite.All";
const STATE_FILE: &str = ".silverdoc-sync.json";
const EVERY: Duration = Duration::from_secs(120);
/// Taille d'un morceau envoyé : un multiple de 320 Kio, imposé par Microsoft.
const CHUNK: usize = 10 * 1024 * 1024;

type Res<T> = anyhow::Result<T>;

// ---------- Connexion ----------

/// Adresses de Microsoft et jetons. Les adresses peuvent être remplacées (variables SILVERDOC_GRAPH_URL et
/// SILVERDOC_LOGIN_URL) pour les essais.
struct Cloud { graph: String, login: String, token_file: PathBuf, http: reqwest::Client, access: Mutex<Option<(String, Instant)>> }

static CLOUD: LazyLock<Cloud> = LazyLock::new(|| {
    let or = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.into());
    Cloud::new(&or("SILVERDOC_GRAPH_URL", "https://graph.microsoft.com/v1.0"), &or("SILVERDOC_LOGIN_URL", "https://login.microsoftonline.com"), crate::data_dir().join("m365-jeton.json"))
});

#[derive(Default, Clone)]
struct LoginState { code: String, url: String, error: String, pending: bool }
static LOGIN: LazyLock<Mutex<LoginState>> = LazyLock::new(Mutex::default);
static STATUS: LazyLock<Mutex<HashMap<i64, Value>>> = LazyLock::new(Mutex::default);
static RUNNING: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(Mutex::default);

fn set_login(f: impl FnOnce(&mut LoginState)) { if let Ok(mut l) = LOGIN.lock() { f(&mut l); } }

/// Réponse d'erreur de Microsoft, en clair.
#[derive(Debug)]
struct Refused { status: u16, code: String, text: String }
impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self.status {
            401 => write!(f, "La connexion à Microsoft 365 a expiré : reconnectez-vous."),
            403 => write!(f, "Microsoft 365 refuse l'accès à ce dossier (droits du compte ou accord du service informatique) : {}", self.text),
            404 => write!(f, "Introuvable dans Microsoft 365 : {}", self.text),
            429 | 503 => write!(f, "Microsoft 365 demande de patienter, nouvel essai plus tard."),
            s => write!(f, "Microsoft 365 a répondu {s} : {}", self.text),
        }
    }
}
impl std::error::Error for Refused {}
fn status_of(e: &anyhow::Error) -> u16 { e.downcast_ref::<Refused>().map(|r| r.status).unwrap_or(0) }

impl Cloud {
    fn new(graph: &str, login: &str, token_file: PathBuf) -> Cloud {
        let http = reqwest::Client::builder().user_agent(concat!("SilverDoc/", env!("CARGO_PKG_VERSION"))).connect_timeout(Duration::from_secs(20)).timeout(Duration::from_secs(300)).build().unwrap_or_default();
        Cloud { graph: graph.trim_end_matches('/').into(), login: login.trim_end_matches('/').into(), token_file, http, access: Mutex::new(None) }
    }

    fn saved(&self) -> Value { std::fs::read(&self.token_file).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or(Value::Null) }
    fn signed_in(&self) -> bool { self.saved()["refresh_token"].is_string() }

    fn keep(&self, t: &Value, conf: &Conf) -> Res<String> {
        let access = t["access_token"].as_str().ok_or_else(|| anyhow::anyhow!("Réponse de connexion illisible"))?.to_string();
        if let Some(r) = t["refresh_token"].as_str() {
            if let Some(d) = self.token_file.parent() { std::fs::create_dir_all(d)?; }
            crate::fichiers::write_whole(&self.token_file, json!({"refresh_token": r, "client_id": conf.client_id, "tenant": conf.tenant}).to_string().as_bytes())?;
            #[cfg(unix)]
            { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&self.token_file, std::fs::Permissions::from_mode(0o600))?; }
        }
        let life = t["expires_in"].as_u64().unwrap_or(3600).saturating_sub(300);
        if let Ok(mut a) = self.access.lock() { *a = Some((access.clone(), Instant::now() + Duration::from_secs(life))); }
        Ok(access)
    }

    fn forget(&self) { if let Ok(mut a) = self.access.lock() { *a = None; } let _ = std::fs::remove_file(&self.token_file); }

    async fn form(&self, conf: &Conf, what: &str, form: &[(&str, &str)]) -> Res<Value> {
        let body: Vec<String> = form.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect();
        let r = self.http.post(format!("{}/{}/oauth2/v2.0/{what}", self.login, conf.tenant)).header("Content-Type", "application/x-www-form-urlencoded").body(body.join("&")).send().await?;
        Ok(r.json().await?)
    }

    /// Jeton d'accès en cours, renouvelé au besoin.
    async fn token(&self) -> Res<String> {
        let current = self.access.lock().ok().and_then(|a| a.clone());
        if let Some((t, _)) = current.filter(|(_, end)| *end > Instant::now()) { return Ok(t); }
        let s = self.saved();
        let expired = || Refused { status: 401, code: String::new(), text: String::new() };
        let refresh = s["refresh_token"].as_str().ok_or_else(expired)?;
        let conf = Conf { client_id: s["client_id"].as_str().unwrap_or("").into(), tenant: s["tenant"].as_str().unwrap_or("").into() };
        let r = self.form(&conf, "token", &[("grant_type", "refresh_token"), ("client_id", &conf.client_id), ("refresh_token", refresh), ("scope", SCOPE)]).await?;
        // Refus définitif : inutile de réessayer toutes les deux minutes
        if r["error"] == "invalid_grant" { self.forget(); return Err(expired().into()); }
        if let Some(e) = r["error"].as_str() { anyhow::bail!("Connexion à Microsoft 365 refusée : {e}"); }
        self.keep(&r, &conf)
    }

    async fn call(&self, m: Method, url: &str, body: Option<Value>, etag: Option<&str>) -> Res<reqwest::Response> {
        let url = if url.starts_with('/') { format!("{}{url}", self.graph) } else { url.to_string() };
        // Le jeton n'est jamais envoyé ailleurs que chez Microsoft Graph
        if !url.starts_with(&format!("{}/", self.graph)) { anyhow::bail!("Adresse inattendue dans la réponse de Microsoft 365"); }
        let mut r = self.http.request(m, url).bearer_auth(self.token().await?);
        if let Some(b) = body { r = r.json(&b); }
        if let Some(t) = etag { r = r.header("If-Match", t); }
        checked(r.send().await?).await
    }
    async fn json(&self, m: Method, url: &str, body: Option<Value>, etag: Option<&str>) -> Res<Value> { Ok(self.call(m, url, body, etag).await?.json().await?) }

    /// Envoie un fichier : nouveau (dossier, nom) ou nouvelle version d'un fichier (identifiant, version attendue).
    async fn upload(&self, drive: &str, target: Target<'_>, data: &[u8]) -> Res<Value> {
        let (base, etag, behavior) = match target {
            Target::New { parent, name } => (format!("/drives/{}/items/{}:/{}:", enc(drive), enc(parent), enc(name)), None, "fail"),
            Target::Replace { id, etag } => (format!("/drives/{}/items/{}", enc(drive), enc(id)), Some(etag), "replace"),
        };
        if data.is_empty() {
            // Une session d'envoi n'accepte pas un fichier vide
            let q = if etag.is_none() { "?@microsoft.graph.conflictBehavior=fail" } else { "" };
            let mut r = self.http.put(format!("{}{base}/content{q}", self.graph)).bearer_auth(self.token().await?).header("Content-Length", "0").body(Vec::new());
            if let Some(t) = etag { r = r.header("If-Match", t); }
            return Ok(checked(r.send().await?).await?.json().await?);
        }
        let s = self.json(Method::POST, &format!("{base}/createUploadSession"), Some(json!({"item": {"@microsoft.graph.conflictBehavior": behavior}})), etag).await?;
        let url = s["uploadUrl"].as_str().ok_or_else(|| anyhow::anyhow!("Session d'envoi refusée"))?;
        let mut last = Value::Null;
        for (i, part) in data.chunks(CHUNK).enumerate() {
            let from = i * CHUNK;
            // Adresse déjà autorisée : pas de jeton
            let r = self.http.put(url).header("Content-Range", format!("bytes {from}-{}/{}", from + part.len() - 1, data.len())).body(part.to_vec()).send().await?;
            last = checked(r).await?.json().await?;
        }
        if !last["id"].is_string() { anyhow::bail!("L'envoi n'a pas été confirmé par Microsoft 365"); }
        Ok(last)
    }
}

enum Target<'a> { New { parent: &'a str, name: &'a str }, Replace { id: &'a str, etag: &'a str } }

async fn checked(r: reqwest::Response) -> Res<reqwest::Response> {
    let status = r.status();
    if status.is_success() { return Ok(r); }
    let v: Value = r.json().await.unwrap_or(Value::Null);
    let e = &v["error"];
    Err(Refused { status: status.as_u16(), code: e["code"].as_str().unwrap_or("").into(), text: e["message"].as_str().unwrap_or("").chars().take(200).collect() }.into())
}

fn enc(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~!".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

// ---------- Réglages ----------

#[derive(Clone, Default, Deserialize)]
struct Conf { #[serde(default)] client_id: String, #[serde(default)] tenant: String }

fn setting(c: &Connection, key: &str) -> Value {
    c.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get::<_, String>(0)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}
fn set_setting(c: &Connection, key: &str, v: &Value) -> rusqlite::Result<()> {
    c.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, v.to_string()]).map(|_| ())
}
fn conf(c: &Connection) -> Conf { serde_json::from_value(setting(c, "m365")).unwrap_or_default() }
/// Réglage qui relie un espace à son dossier distant.
pub fn link_key(space: i64) -> String { format!("m365_espace_{space}") }

/// Dossier distant d'un espace, et dossier local où il est recopié.
struct Link { drive: String, item: String, dir: PathBuf }
fn link_of(c: &Connection, space: i64) -> Option<Link> {
    let v = setting(c, &link_key(space));
    let dir = PathBuf::from(v["dir"].as_str()?);
    // Le dossier du projet a été changé depuis dans les réglages de l'espace : la liaison ne s'applique plus
    if crate::fichiers::space_root(c, space).as_deref() != Some(&*dir) { return None; }
    Some(Link { drive: v["drive"].as_str()?.into(), item: v["item"].as_str()?.into(), dir })
}

// ---------- Synchronisation ----------

/// Élément distant (toute la bibliothèque est suivie : les déplacements vers et depuis le dossier relié sont ainsi vus).
#[derive(Clone, Serialize, Deserialize)]
struct Remote { name: String, parent: String, folder: bool, etag: String, modified: i64 }

/// Ce qui était identique des deux côtés à la fin du dernier passage.
#[derive(Clone, Serialize, Deserialize)]
struct Synced { path: String, folder: bool, etag: String, size: u64, mtime: u64 }

#[derive(Default, Serialize, Deserialize)]
struct Memory {
    /// Dossier distant auquel cet état se rapporte.
    #[serde(default)] base: String,
    #[serde(default)] delta: String,
    #[serde(default)] items: BTreeMap<String, Remote>,
    #[serde(default)] synced: BTreeMap<String, Synced>,
}
impl Memory {
    fn read(dir: &FsPath) -> Memory { std::fs::read(dir.join(STATE_FILE)).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default() }
}

#[derive(Clone, PartialEq, Debug)]
struct Local { folder: bool, size: u64, mtime: u64 }
impl Local { fn same_as(&self, s: &Synced) -> bool { self.size == s.size && self.mtime == s.mtime } }

#[derive(Default, Debug, PartialEq)]
struct Report { down: usize, up: usize, moved: usize, conflicts: usize, set_aside: usize, waiting: usize }

fn local_of(p: &FsPath) -> Option<Local> {
    let m = std::fs::metadata(p).ok()?;
    Some(Local { folder: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() }, mtime: m.modified().ok()?.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) })
}

/// Contenu du dossier local, sans les fichiers temporaires ni techniques.
fn walk(root: &FsPath, rel: &str, out: &mut BTreeMap<String, Local>) -> Res<()> {
    for e in std::fs::read_dir(root.join(rel))? {
        let e = e?;
        let name = e.file_name().to_string_lossy().to_string();
        let low = name.to_lowercase();
        if name.starts_with(['.', '~']) || low.ends_with(".tmp") || low == "desktop.ini" || low == "thumbs.db" || e.file_type()?.is_symlink() { continue; }
        let path = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        let Some(l) = local_of(&e.path()) else { continue };
        let folder = l.folder;
        out.insert(path.clone(), l);
        if folder { walk(root, &path, out)?; }
    }
    Ok(())
}

/// Un nom reçu de Microsoft ne doit jamais faire sortir du dossier local, ni viser un fichier technique.
fn plain_name(n: &str) -> bool { !n.is_empty() && !n.starts_with(['.', '~']) && !n.contains(['/', '\\', ':', '\0']) }

/// Chemins des éléments rangés sous le dossier relié.
fn remote_paths(items: &BTreeMap<String, Remote>, base: &str) -> BTreeMap<String, String> {
    items.iter().filter(|(id, _)| *id != base).filter_map(|(id, it)| {
        let (mut parts, mut cur) = (vec![it.name.as_str()], it.parent.as_str());
        while cur != base {
            let p = items.get(cur)?;
            parts.push(&p.name);
            cur = &p.parent;
            if parts.len() > 60 { return None; }
        }
        if !parts.iter().all(|p| plain_name(p)) { return None; }
        parts.reverse();
        Some((id.clone(), parts.join("/")))
    }).collect()
}

fn parent_of(p: &str) -> &str { p.rsplit_once('/').map(|x| x.0).unwrap_or("") }
fn name_of(p: &str) -> &str { p.rsplit_once('/').map(|x| x.1).unwrap_or(p) }
fn inside(p: &str, dir: &str) -> bool { p.strip_prefix(dir).is_some_and(|r| r.starts_with('/')) }

/// « 2026-12-22T10:00:00Z » en secondes.
fn seconds(iso: &str) -> i64 {
    let n = |r: std::ops::Range<usize>| iso.get(r).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let (y, m, d) = (n(0..4), n(5..7), n(8..10));
    if y < 1970 { return 0; }
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    days * 86400 + n(11..13) * 3600 + n(14..16) * 60 + n(17..19)
}

struct Sync<'a> { cloud: &'a Cloud, link: &'a Link, mem: Memory, rep: Report }

impl Sync<'_> {
    fn at(&self, rel: &str) -> PathBuf { self.link.dir.join(rel) }
    fn item_url(&self, id: &str) -> String { format!("/drives/{}/items/{}", enc(&self.link.drive), enc(id)) }
    fn save(&self) -> Res<()> { Ok(crate::fichiers::write_whole(&self.link.dir.join(STATE_FILE), serde_json::to_string(&self.mem)?.as_bytes())?) }
    fn scan(&self) -> Res<BTreeMap<String, Local>> { let mut m = BTreeMap::new(); walk(&self.link.dir, "", &mut m)?; Ok(m) }

    fn note(&mut self, id: &str, path: &str, etag: &str) {
        if let Some(l) = local_of(&self.at(path)) { self.mem.synced.insert(id.into(), Synced { path: path.into(), folder: l.folder, etag: etag.into(), size: l.size, mtime: l.mtime }); }
    }

    /// Retient un élément reçu de Microsoft. Renvoie son identifiant.
    fn remember(&mut self, v: &Value) -> Option<String> {
        let id = v["id"].as_str()?.to_string();
        let old = self.mem.items.get(&id);
        let s = |x: &Value, d: Option<&String>| x.as_str().map(String::from).or_else(|| d.cloned()).unwrap_or_default();
        let it = Remote {
            name: s(&v["name"], old.map(|o| &o.name)),
            parent: s(&v["parentReference"]["id"], old.map(|o| &o.parent)),
            folder: v["folder"].is_object() || v["root"].is_object(),
            etag: s(&v["eTag"], old.map(|o| &o.etag)),
            modified: v["lastModifiedDateTime"].as_str().map(seconds).unwrap_or(0),
        };
        self.mem.items.insert(id.clone(), it);
        Some(id)
    }

    /// Changements distants depuis le dernier passage.
    async fn read_changes(&mut self) -> Res<()> {
        let first = format!("/drives/{}/root/delta", enc(&self.link.drive));
        let mut url = if self.mem.delta.is_empty() { self.mem.items.clear(); first.clone() } else { self.mem.delta.clone() };
        let mut restarted = false;
        loop {
            let page = match self.cloud.json(Method::GET, &url, None, None).await {
                Ok(p) => p,
                // Repère trop ancien : Microsoft demande de tout relire
                Err(e) if status_of(&e) == 410 && !restarted => { restarted = true; self.mem.items.clear(); url = first.clone(); continue; }
                Err(e) => return Err(e),
            };
            for v in page["value"].as_array().into_iter().flatten() {
                if !v["deleted"].is_object() { self.remember(v); } else if let Some(id) = v["id"].as_str() { self.mem.items.remove(id); }
            }
            if let Some(n) = page["@odata.nextLink"].as_str() { url = n.to_string(); continue; }
            self.mem.delta = page["@odata.deltaLink"].as_str().unwrap_or("").to_string();
            break;
        }
        // Dossier relié supprimé ou devenu inaccessible : surtout ne rien ranger ici
        if !self.mem.items.contains_key(&self.link.item) { anyhow::bail!("Le dossier relié n'existe plus dans Teams. Vos fichiers restent sur ce poste."); }
        Ok(())
    }

    /// Dossiers distants : chemin → identifiant.
    fn folders(&self) -> HashMap<String, String> {
        let mut m: HashMap<String, String> = remote_paths(&self.mem.items, &self.link.item).into_iter().filter(|(id, _)| self.mem.items[id].folder).map(|(id, p)| (p, id)).collect();
        m.insert(String::new(), self.link.item.clone());
        m
    }

    /// Un dossier (ou fichier) a changé de place : ce qu'il contient aussi.
    fn shift(&mut self, old: &str, new: &str) {
        for s in self.mem.synced.values_mut() {
            if s.path == old { s.path = new.into(); } else if inside(&s.path, old) { s.path = format!("{new}{}", &s.path[old.len()..]); }
        }
    }

    /// Renomme ou déplace un élément distant pour suivre ce qui a été fait dans SilverDoc.
    async fn move_remote(&mut self, id: &str, to: &str) -> Res<bool> {
        let Some(parent) = self.folders().get(parent_of(to)).cloned() else { return Ok(false) };
        let v = match self.cloud.json(Method::PATCH, &self.item_url(id), Some(json!({"name": name_of(to), "parentReference": {"id": parent}})), None).await {
            Ok(v) => v,
            // Supprimé, nom déjà pris ou fichier ouvert : au prochain passage
            Err(e) if [404, 409, 412, 423].contains(&status_of(&e)) => { self.rep.waiting += 1; return Ok(false); }
            Err(e) => return Err(e),
        };
        self.remember(&v);
        let old = self.mem.synced.get(id).map(|s| s.path.clone()).unwrap_or_default();
        self.shift(&old, to);
        if let (Some(s), Some(it)) = (self.mem.synced.get_mut(id), self.mem.items.get(id)) { s.etag = it.etag.clone(); }
        self.rep.moved += 1;
        Ok(true)
    }

    /// Premier élément renommé ou déplacé sur ce poste : (identifiant, nouveau chemin).
    fn local_move(&self, tried: &HashSet<String>) -> Res<Option<(String, String)>> {
        let local = self.scan()?;
        let remote = remote_paths(&self.mem.items, &self.link.item);
        let tracked: HashSet<&str> = self.mem.synced.values().map(|s| s.path.as_str()).collect();
        let fresh: Vec<(&String, &Local)> = local.iter().filter(|(p, _)| !tracked.contains(p.as_str())).collect();
        if fresh.is_empty() { return Ok(None); }
        // Disparu ici, inchangé là-bas ; les dossiers d'abord, du plus haut au plus profond
        let mut gone: Vec<(&String, &Synced)> = self.mem.synced.iter().filter(|(id, s)| !local.contains_key(&s.path) && remote.get(*id) == Some(&s.path)).collect();
        gone.sort_by_key(|(_, s)| (!s.folder, s.path.matches('/').count(), &s.path));
        let before = |dir: &str| -> HashSet<&str> { tracked.iter().filter(|p| inside(p, dir) && parent_of(p) == dir).map(|p| name_of(p)).collect() };
        let now = |dir: &str| -> HashSet<&str> { local.keys().filter(|p| inside(p, dir) && parent_of(p) == dir).map(|p| name_of(p)).collect() };
        for (id, s) in gone.iter().filter(|(id, _)| !tried.contains(*id)) {
            let found: Vec<&String> = if s.folder {
                let had = before(&s.path);
                if had.is_empty() {
                    // Dossier vide : reconnu seulement s'il n'y a qu'une possibilité au même endroit
                    let dir = parent_of(&s.path);
                    if gone.iter().filter(|(_, g)| g.folder && parent_of(&g.path) == dir && before(&g.path).is_empty()).count() > 1 { continue; }
                    fresh.iter().filter(|(p, l)| l.folder && parent_of(p) == dir && now(p).is_empty()).map(|(p, _)| *p).collect()
                } else {
                    fresh.iter().filter(|(p, l)| l.folder && had.intersection(&now(p)).count() * 2 >= had.len()).map(|(p, _)| *p).collect()
                }
            } else {
                if gone.iter().filter(|(_, g)| !g.folder && g.size == s.size && g.mtime == s.mtime).count() > 1 { continue; }
                fresh.iter().filter(|(_, l)| !l.folder && l.same_as(s)).map(|(p, _)| *p).collect()
            };
            if let [one] = found[..] { return Ok(Some((id.to_string(), one.clone()))); }
        }
        Ok(None)
    }

    /// Renommages et déplacements faits sur ce poste : l'élément distant est déplacé, son historique est gardé.
    async fn follow_local_moves(&mut self) -> Res<()> {
        let mut tried = HashSet::new();
        while let Some((id, to)) = self.local_move(&tried)? {
            if !self.ensure_folder(parent_of(&to)).await? || !self.move_remote(&id, &to).await? { tried.insert(id); }
            self.save()?;
        }
        Ok(())
    }

    /// Crée au besoin un dossier distant et ceux qui le contiennent.
    async fn ensure_folder(&mut self, path: &str) -> Res<bool> {
        let mut dir = String::new();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let parent = dir.clone();
            dir = if dir.is_empty() { part.to_string() } else { format!("{dir}/{part}") };
            if !self.folders().contains_key(&dir) && !self.create_folder(&parent, &dir).await? { return Ok(false); }
        }
        Ok(true)
    }

    async fn create_folder(&mut self, parent: &str, path: &str) -> Res<bool> {
        let Some(pid) = self.folders().get(parent).cloned() else { return Ok(false) };
        let base = self.item_url(&pid);
        let v = match self.cloud.json(Method::POST, &format!("{base}/children"), Some(json!({"name": name_of(path), "folder": {}, "@microsoft.graph.conflictBehavior": "fail"})), None).await {
            Ok(v) => v,
            // Créé au même moment par quelqu'un d'autre : c'est le même dossier
            Err(e) if status_of(&e) == 409 => self.cloud.json(Method::GET, &format!("{base}:/{}", enc(name_of(path))), None, None).await?,
            Err(e) => return Err(e),
        };
        // Un fichier porte déjà ce nom là-bas
        if !v["folder"].is_object() { self.rep.waiting += 1; return Ok(false); }
        let etag = v["eTag"].as_str().unwrap_or("").to_string();
        if let Some(id) = self.remember(&v) { self.note(&id, path, &etag); }
        Ok(true)
    }

    /// Range un fichier local à côté sous un autre nom, pour ne jamais l'écraser. Il sera envoyé comme un nouveau fichier.
    fn set_beside(&mut self, path: &str) -> Res<()> {
        let p = self.at(path);
        let part = |x: Option<&std::ffi::OsStr>| x.map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        let dir = p.parent().unwrap_or(&self.link.dir);
        let name = crate::fichiers::free_name(dir, &format!("{} (version de ce poste)", part(p.file_stem())), &part(p.extension()));
        std::fs::rename(&p, dir.join(name))?;
        self.rep.conflicts += 1;
        Ok(())
    }

    /// Télécharge un fichier. `expected` : état local au moment de décider ; s'il a changé depuis, rien n'est écrasé.
    async fn download(&mut self, id: &str, path: &str, expected: Option<&Local>) -> Res<()> {
        let it = self.mem.items[id].clone();
        let data = self.cloud.call(Method::GET, &format!("{}/content", self.item_url(id)), None, None).await?.bytes().await?;
        let p = self.at(path);
        if let Some(now) = local_of(&p) {
            if !self.mem.synced.contains_key(id) {
                // Déjà là sans être suivi : le même contenu, ou une autre version à garder
                if std::fs::read(&p).is_ok_and(|d| d == data) { self.note(id, path, &it.etag); return Ok(()); }
                self.set_beside(path)?;
            } else if Some(&now) != expected { self.rep.waiting += 1; return Ok(()); }
        }
        if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
        crate::fichiers::write_whole(&p, &data)?;
        if it.modified > 0 { let _ = std::fs::File::options().write(true).open(&p).and_then(|f| f.set_modified(UNIX_EPOCH + Duration::from_secs(it.modified as u64))); }
        self.note(id, path, &it.etag);
        self.rep.down += 1;
        Ok(())
    }

    async fn send(&mut self, path: &str, target: Target<'_>) -> Res<()> {
        let before = local_of(&self.at(path));
        // Fichier en cours d'écriture ou tenu par Word : au prochain passage
        let (Some(before), Ok(data)) = (before, std::fs::read(self.at(path))) else { self.rep.waiting += 1; return Ok(()) };
        match self.cloud.upload(&self.link.drive, target, &data).await {
            Ok(v) => {
                let etag = v["eTag"].as_str().unwrap_or("").to_string();
                // État lu avant l'envoi : un fichier modifié pendant l'envoi repartira au prochain passage
                if let Some(id) = self.remember(&v) { self.mem.synced.insert(id, Synced { path: path.into(), folder: false, etag, size: before.size, mtime: before.mtime }); }
                self.rep.up += 1;
                Ok(())
            }
            // Changé là-bas entre-temps, nom déjà pris, ou document ouvert par un collègue
            Err(e) if [409, 412, 423].contains(&status_of(&e)) => { self.rep.waiting += 1; Ok(()) }
            Err(e) => Err(e),
        }
    }

    /// Dossiers créés, renommés ou déplacés dans Teams. Faux si un fichier ouvert empêche de continuer.
    fn apply_folders(&mut self, folders: &[(String, String)]) -> Res<bool> {
        for (id, path) in folders {
            if let Some(old) = self.mem.synced.get(id).map(|s| s.path.clone()).filter(|o| o != path) {
                if self.at(&old).is_dir() && (!self.at(path).exists() || old.to_lowercase() == path.to_lowercase()) {
                    if let Some(d) = self.at(path).parent() { std::fs::create_dir_all(d)?; }
                    if std::fs::rename(self.at(&old), self.at(path)).is_err() { self.rep.waiting += 1; return Ok(false); }
                    self.rep.moved += 1;
                }
                self.shift(&old, path);
            }
            // Un fichier de ce poste porte ce nom
            if self.at(path).is_file() { self.set_beside(path)?; }
            std::fs::create_dir_all(self.at(path))?;
            let etag = self.mem.items[id].etag.clone();
            self.note(id, path, &etag);
        }
        Ok(true)
    }

    /// Un fichier présent dans Teams : reçu, envoyé, ou gardé en double s'il a changé des deux côtés.
    async fn apply_file(&mut self, id: &str, path: &str) -> Res<()> {
        let etag = self.mem.items[id].etag.clone();
        let Some(mut s) = self.mem.synced.get(id).cloned() else { return self.download(id, path, None).await };
        if s.path != path {
            let (old, new) = (self.at(&s.path), self.at(path));
            if old.is_file() && (!new.exists() || s.path.to_lowercase() == path.to_lowercase()) {
                if std::fs::rename(&old, &new).is_err() { self.rep.waiting += 1; return Ok(()); }
                self.rep.moved += 1;
            }
            s.path = path.to_string();
            self.mem.synced.insert(id.to_string(), s.clone());
        }
        let now = local_of(&self.at(path));
        let changed_there = s.etag != etag;
        match &now {
            Some(l) if l.same_as(&s) && !changed_there => Ok(()),
            Some(l) if !l.same_as(&s) && !changed_there => self.send(path, Target::Replace { id, etag: &etag }).await,
            Some(_) if crate::fichiers::locked_by(&self.at(path)).is_some() => { self.rep.waiting += 1; Ok(()) }
            Some(l) if !l.same_as(&s) => { self.set_beside(path)?; self.download(id, path, None).await }
            l => self.download(id, path, l.as_ref()).await,
        }
    }

    /// Supprimés dans Teams : mis de côté ici, ou renvoyés plus loin s'ils ont été modifiés sur ce poste.
    fn apply_removals(&mut self, remote: &BTreeMap<String, String>) -> Res<()> {
        let mut gone: Vec<(String, Synced)> = self.mem.synced.iter().filter(|(id, _)| !remote.contains_key(*id)).map(|(i, s)| (i.clone(), s.clone())).collect();
        gone.sort_by_key(|(_, s)| (s.folder, std::cmp::Reverse(s.path.matches('/').count())));
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0).to_string();
        for (id, s) in gone {
            let p = self.at(&s.path);
            // Un autre élément a pris cette place
            let taken = self.mem.synced.iter().any(|(i, o)| *i != id && o.path == s.path);
            if s.folder { let _ = std::fs::remove_dir(&p); } // ne retire qu'un dossier vide
            else if !taken && local_of(&p).is_some_and(|l| l.same_as(&s)) {
                let to = self.link.dir.join(".corbeille").join(&stamp).join(&s.path);
                if let Some(d) = to.parent() { std::fs::create_dir_all(d)?; }
                if std::fs::rename(&p, &to).is_err() { self.rep.waiting += 1; continue; }
                self.rep.set_aside += 1;
            }
            self.mem.synced.remove(&id);
        }
        Ok(())
    }

    /// Dossiers et fichiers créés sur ce poste.
    async fn send_new(&mut self) -> Res<()> {
        let tracked: HashSet<String> = self.mem.synced.values().map(|s| s.path.clone()).collect();
        for (path, l) in self.scan()?.iter().filter(|(p, _)| !tracked.contains(*p)) {
            if l.folder { self.ensure_folder(path).await?; }
            else if let Some(parent) = self.folders().get(parent_of(path)).cloned() { self.send(path, Target::New { parent: &parent, name: name_of(path) }).await?; }
            self.save()?;
        }
        Ok(())
    }

    async fn run(&mut self) -> Res<()> {
        std::fs::create_dir_all(&self.link.dir)?;
        if self.mem.base != self.link.item { self.mem = Memory { base: self.link.item.clone(), ..Default::default() }; }
        self.read_changes().await?;
        self.save()?;
        self.follow_local_moves().await?;

        let remote = remote_paths(&self.mem.items, &self.link.item);
        let mut all: Vec<(String, String)> = remote.iter().map(|(i, p)| (i.clone(), p.clone())).collect();
        all.sort_by_key(|(_, p)| (p.matches('/').count(), p.clone()));
        let (folders, files): (Vec<_>, Vec<_>) = all.into_iter().partition(|(id, _)| self.mem.items[id].folder);
        let free = self.apply_folders(&folders)?;
        self.save()?;
        if !free { return Ok(()); }
        for (id, path) in &files {
            let before = self.mem.synced.get(id).map(|s| (s.path.clone(), s.etag.clone(), s.mtime));
            // Un fichier supprimé entre la lecture des changements et maintenant sera vu au prochain passage
            match self.apply_file(id, path).await { Err(e) if status_of(&e) == 404 => self.rep.waiting += 1, r => r? }
            if self.mem.synced.get(id).map(|s| (s.path.clone(), s.etag.clone(), s.mtime)) != before { self.save()?; }
        }
        self.apply_removals(&remote)?;
        self.save()?;
        self.send_new().await
    }
}

async fn sync_link(cloud: &Cloud, link: &Link) -> Res<Report> {
    let mut s = Sync { cloud, link, mem: Memory::read(&link.dir), rep: Report::default() };
    s.run().await?;
    Ok(s.rep)
}

/// Un passage pour un espace. Renvoie l'état affiché dans les réglages.
async fn sync_space(db: &crate::db::Db, space: i64) -> R<Value> {
    struct Busy(i64);
    impl Drop for Busy { fn drop(&mut self) { if let Ok(mut r) = RUNNING.lock() { r.remove(&self.0); } } }
    let link = link_of(&db.lock().unwrap(), space).ok_or_else(|| bad("Cet espace n'est pas relié à Microsoft 365"))?;
    if !RUNNING.lock().is_ok_and(|mut r| r.insert(space)) { return Err(bad("Une synchronisation est déjà en cours pour cet espace")); }
    let _busy = Busy(space);
    let done = sync_link(&CLOUD, &link).await;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let v = match &done {
        Ok(r) => {
            if *r != Report::default() { crate::say!("Microsoft 365, espace {space} : {r:?}"); }
            json!({"at": now, "down": r.down, "up": r.up, "moved": r.moved, "conflicts": r.conflicts, "set_aside": r.set_aside, "waiting": r.waiting})
        }
        Err(e) => {
            let code = e.downcast_ref::<Refused>().map(|r| r.code.as_str()).unwrap_or("");
            crate::say!("Microsoft 365, espace {space} : {e} {code}");
            json!({"at": now, "error": e.to_string()})
        }
    };
    if let Ok(mut s) = STATUS.lock() { s.insert(space, v.clone()); }
    Ok(v)
}

/// Synchronise les espaces reliés toutes les deux minutes. Sans compte connecté, ne fait rien.
pub async fn keep_in_sync(db: crate::db::Db) {
    loop {
        tokio::time::sleep(EVERY).await;
        if !CLOUD.signed_in() { continue; }
        let ids = linked(&db.lock().unwrap());
        for id in ids { let _ = sync_space(&db, id).await; }
    }
}

fn linked(c: &Connection) -> Vec<i64> {
    let ids: Vec<i64> = c.prepare("SELECT id FROM spaces ORDER BY position, id").and_then(|mut st| st.query_map([], |r| r.get(0))?.collect()).unwrap_or_default();
    ids.into_iter().filter(|i| link_of(c, *i).is_some()).collect()
}

// ---------- Adresses ----------

async fn overview(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let conf = conf(&c);
    let l = LOGIN.lock().map(|l| l.clone()).unwrap_or_default();
    let status = STATUS.lock().map(|s| s.clone()).unwrap_or_default();
    let names: Vec<(i64, String)> = c.prepare("SELECT id, name FROM spaces ORDER BY position, id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let spaces: Vec<Value> = names.into_iter().map(|(id, name)| {
        json!({"id": id, "name": name, "projet": crate::doc::space_meta(&c, id)["type"] == "projet", "linked": link_of(&c, id).is_some(), "folder": setting(&c, &link_key(id))["name"], "root": crate::fichiers::space_root(&c, id), "status": status.get(&id)})
    }).collect();
    Ok(Json(json!({"client_id": conf.client_id, "tenant": conf.tenant, "signed_in": CLOUD.signed_in(), "login": {"code": l.code, "url": l.url, "error": l.error, "pending": l.pending}, "spaces": spaces})))
}

async fn configure(State(s): State<AppState>, Json(b): Json<Conf>) -> R<Json<Value>> {
    let (client_id, tenant) = (b.client_id.trim(), b.tenant.trim());
    let ok = |v: &str| !v.is_empty() && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'.');
    if !ok(client_id) || !ok(tenant) { return Err(bad("Renseignez l'ID d'application et l'ID de locataire donnés par le service informatique")); }
    set_setting(&s.db.lock().unwrap(), "m365", &json!({"client_id": client_id, "tenant": tenant}))?;
    Ok(Json(json!({"ok": true})))
}

/// Connexion par code : la personne le saisit sur la page de Microsoft, SilverDoc ne voit jamais son mot de passe.
async fn login(State(s): State<AppState>) -> R<Json<Value>> {
    let conf = conf(&s.db.lock().unwrap());
    if conf.client_id.is_empty() { return Err(bad("Renseignez d'abord l'ID d'application et l'ID de locataire")); }
    let r = CLOUD.form(&conf, "devicecode", &[("client_id", &conf.client_id), ("scope", SCOPE)]).await.map_err(|e| bad(format!("Microsoft est injoignable depuis ce poste : {e}")))?;
    let first_line = |v: &Value, d: &str| v["error_description"].as_str().and_then(|t| t.lines().next()).unwrap_or(d).to_string();
    let Some(device) = r["device_code"].as_str().map(String::from) else { return Err(bad(format!("Microsoft refuse la connexion : {}", first_line(&r, "réponse illisible")))) };
    let (code, url) = (r["user_code"].as_str().unwrap_or("").to_string(), r["verification_uri"].as_str().unwrap_or("").to_string());
    if !url.starts_with("https://") { return Err(bad("Adresse de connexion inattendue")); }
    let end = Instant::now() + Duration::from_secs(r["expires_in"].as_u64().unwrap_or(900));
    let mut wait = r["interval"].as_u64().unwrap_or(5).clamp(1, 60);
    set_login(|l| *l = LoginState { code: code.clone(), url: url.clone(), error: String::new(), pending: true });
    let mine = code.clone();
    tokio::spawn(async move {
        let stop = |e: &str| set_login(|l| if l.code == mine { *l = LoginState { error: e.into(), ..Default::default() } });
        while Instant::now() < end {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            // Annulée, ou remplacée par une autre demande de code
            if !LOGIN.lock().is_ok_and(|l| l.code == mine && l.pending) { return; }
            let Ok(t) = CLOUD.form(&conf, "token", &[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", &conf.client_id), ("device_code", &device)]).await else { continue };
            match t["error"].as_str() {
                None => return stop(&CLOUD.keep(&t, &conf).err().map(|e| e.to_string()).unwrap_or_default()),
                Some("authorization_pending") => {}
                Some("slow_down") => wait += 5,
                Some("authorization_declined") => return stop("La connexion a été refusée."),
                Some("expired_token") => break,
                Some(_) => return stop(&first_line(&t, "Connexion refusée")),
            }
        }
        stop("Le code a expiré : recommencez.");
    });
    Ok(Json(json!({"code": code, "url": url})))
}

async fn logout() -> Json<Value> {
    CLOUD.forget();
    set_login(|l| *l = LoginState::default());
    Json(json!({"ok": true}))
}

#[derive(Deserialize)]
struct LinkIn { url: String }

/// Relie un espace au dossier Teams dont on a collé le lien.
async fn link(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<LinkIn>) -> R<Json<Value>> {
    let dir = {
        let c = s.db.lock().unwrap();
        let name: String = c.query_row("SELECT name FROM spaces WHERE id=?1", [id], |r| r.get(0)).optional()?.ok_or_else(not_found)?;
        if crate::doc::space_meta(&c, id)["type"] != "projet" { return Err(bad("Seul un espace de type projet peut être relié à Teams")); }
        let mine = crate::data_dir().join("Teams").join(format!("{} ({id})", crate::fichiers::safe_name(&name)));
        match crate::fichiers::space_root(&c, id) {
            // Déjà relié auparavant : on reprend le même dossier
            Some(d) if d.starts_with(crate::data_dir().join("Teams")) => d,
            Some(_) => return Err(bad("Cet espace a déjà un dossier OneDrive sur ce poste : gardez-le, ou retirez-le d'abord dans les réglages de l'espace.")),
            None => mine,
        }
    };
    if !b.url.trim().starts_with("https://") { return Err(bad("Collez le lien du dossier : dans Teams, onglet Fichiers, ⋯ puis « Copier le lien »")); }
    let share = format!("u!{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b.url.trim()));
    let v = CLOUD.json(Method::GET, &format!("/shares/{share}/driveItem"), None, None).await.map_err(|e| bad(e.to_string()))?;
    let (Some(item), Some(drive)) = (v["id"].as_str(), v["parentReference"]["driveId"].as_str()) else { return Err(bad("Ce lien ne mène pas à un dossier Teams ou SharePoint")) };
    if !v["folder"].is_object() { return Err(bad("Ce lien mène à un fichier : copiez le lien du dossier")); }
    std::fs::create_dir_all(&dir)?;
    // Les fichiers d'un autre dossier Teams ne doivent pas être envoyés dans celui-ci
    let before = Memory::read(&dir).base;
    if !before.is_empty() && before != item { return Err(bad(format!("Le dossier {} contient encore les fichiers d'une autre liaison : déplacez-le, puis recommencez.", dir.display()))); }
    {
        let c = s.db.lock().unwrap();
        let mut meta = crate::doc::space_meta(&c, id);
        meta["root"] = json!(dir.to_string_lossy());
        meta["url"] = json!(v["webUrl"].as_str().unwrap_or(""));
        crate::api::atomic(&c, || {
            c.execute("UPDATE spaces SET meta=?1 WHERE id=?2", params![meta.to_string(), id])?;
            Ok(set_setting(&c, &link_key(id), &json!({"drive": drive, "item": item, "name": v["name"], "dir": dir.to_string_lossy()}))?)
        })?;
    }
    Ok(Json(sync_space(&s.db, id).await?))
}

/// Arrête la liaison. Les fichiers restent dans Teams et dans le dossier local.
async fn unlink(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    c.execute("DELETE FROM settings WHERE key=?1", [link_key(id)])?;
    Ok(Json(json!({"dir": crate::fichiers::space_root(&c, id)})))
}

async fn sync_now(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> { Ok(Json(sync_space(&s.db, id).await?)) }

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use axum::{body::Bytes, extract::Request, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}};

    /// Imitation de Microsoft Graph : une bibliothèque en mémoire, avec versions et suivi des changements.
    #[derive(Default)]
    struct Fake { items: BTreeMap<String, (Value, Vec<u8>)>, log: Vec<String>, next: usize, sessions: HashMap<String, (String, String, Vec<u8>)>, gone: bool, base: String }
    type Shared = Arc<Mutex<Fake>>;
    impl Fake {
        fn touch(&mut self, id: &str) { self.next += 1; let n = self.next; if let Some(i) = self.items.get_mut(id) { i.0["eTag"] = json!(format!("v{n}")); } self.log.push(id.into()); }
        fn put(&mut self, id: Option<&str>, parent: &str, name: &str, data: Option<&[u8]>) -> String {
            self.next += 1;
            let id = id.map(String::from).unwrap_or(format!("ID{}", self.next));
            let mut v = json!({"id": id, "name": name, "parentReference": {"id": parent, "driveId": "D"}, "lastModifiedDateTime": "2026-01-02T03:04:05Z"});
            v[if data.is_some() { "file" } else { "folder" }] = json!({});
            self.items.insert(id.clone(), (v, data.unwrap_or(b"").to_vec()));
            self.touch(&id);
            id
        }
        fn write(&mut self, id: &str, data: &str) { self.items.get_mut(id).unwrap().1 = data.into(); self.touch(id); }
        fn set(&mut self, id: &str, name: &str, parent: &str) { let v = &mut self.items.get_mut(id).unwrap().0; v["name"] = json!(name); v["parentReference"]["id"] = json!(parent); self.touch(id); }
        fn remove(&mut self, id: &str) { self.items.remove(id); self.log.push(id.into()); }
        fn find(&self, parent: &str, name: &str) -> Option<String> { self.items.iter().find(|(_, (v, _))| v["parentReference"]["id"] == parent && v["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))).map(|(i, _)| i.clone()) }
        fn path(&self, id: &str) -> String {
            let v = &self.items[id].0;
            let (p, n) = (v["parentReference"]["id"].as_str().unwrap(), v["name"].as_str().unwrap());
            if p == "BASE" { n.into() } else { format!("{}/{n}", self.path(p)) }
        }
        fn tree(&self) -> BTreeMap<String, String> { self.items.iter().filter(|(i, (v, _))| *i != "ROOT" && v["parentReference"]["id"] != "ROOT").map(|(i, (_, d))| (self.path(i), String::from_utf8_lossy(d).into())).collect() }
        fn show(&self, id: &str) -> Response { Json(self.items[id].0.clone()).into_response() }
        fn session(&mut self, a: &str, b: &str) -> Response {
            self.next += 1;
            let k = format!("s{}", self.next);
            self.sessions.insert(k.clone(), (a.into(), b.into(), vec![]));
            Json(json!({"uploadUrl": format!("{}/envoi/{k}", self.base)})).into_response()
        }
    }
    fn err(s: u16, c: &str) -> Response { (StatusCode::from_u16(s).unwrap(), Json(json!({"error": {"code": c, "message": c}}))).into_response() }

    async fn serve(State(f): State<Shared>, req: Request) -> Response {
        let (m, uri, h) = (req.method().to_string(), req.uri().clone(), req.headers().clone());
        let body: Bytes = axum::body::to_bytes(req.into_body(), usize::MAX).await.unwrap();
        let j: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let dec = |s: &str| { let mut h = HeaderMap::new(); h.insert("x-silverdoc-user", s.parse().unwrap()); crate::api::user_of(&h) };
        let path = uri.path().to_string();
        let mut f = f.lock().unwrap();
        if path.ends_with("/token") {
            let good = String::from_utf8_lossy(&body).contains("refresh_token=bon");
            return if good { Json(json!({"access_token": "ACCES", "refresh_token": "bon", "expires_in": 3600})).into_response() } else { (StatusCode::BAD_REQUEST, Json(json!({"error": "invalid_grant"}))).into_response() };
        }
        if let Some(s) = path.strip_prefix("/envoi/") {
            assert!(!h.contains_key("authorization"), "pas de jeton sur l'adresse d'envoi");
            let total: usize = h["content-range"].to_str().unwrap().split('/').nth(1).unwrap().parse().unwrap();
            let e = f.sessions.get_mut(s).unwrap();
            e.2.extend_from_slice(&body);
            if e.2.len() < total { return (StatusCode::ACCEPTED, Json(json!({"nextExpectedRanges": []}))).into_response(); }
            let (a, b, d) = f.sessions.remove(s).unwrap();
            let id = if a == "=" { f.items.get_mut(&b).unwrap().1 = d; f.touch(&b); b } else { f.put(None, &a, &b, Some(&d)) };
            return f.show(&id);
        }
        assert_eq!(h["authorization"], "Bearer ACCES");
        let p = path.strip_prefix("/v1.0/drives/D/").unwrap().to_string();
        if p == "root/delta" {
            let from: usize = uri.query().and_then(|q| q.split("token=").nth(1)).map(|n| n.parse().unwrap()).unwrap_or(0);
            if from > 0 && std::mem::take(&mut f.gone) { return err(410, "resyncRequired"); }
            // Deux changements par page, comme une grande bibliothèque
            let end = (from + 2).min(f.log.len());
            let value: Vec<Value> = f.log[from..end].iter().map(|i| f.items.get(i).map(|x| x.0.clone()).unwrap_or(json!({"id": i, "deleted": {}}))).collect();
            let next = if end < f.log.len() { "@odata.nextLink" } else { "@odata.deltaLink" };
            return Json(json!({"value": value, next: format!("{}/v1.0/drives/D/root/delta?token={end}", f.base)})).into_response();
        }
        let rest = p.strip_prefix("items/").unwrap().to_string();
        if let Some((parent, name)) = rest.split_once(":/") {
            let (name, action) = name.split_once(":/").map(|(a, b)| (dec(a), b)).unwrap_or((dec(name), ""));
            let there = f.find(parent, &name);
            return match (action, there) {
                ("", Some(i)) => f.show(&i),
                ("", None) => err(404, "itemNotFound"),
                (_, Some(_)) => err(409, "nameAlreadyExists"),
                ("createUploadSession", None) => f.session(parent, &name),
                _ => { let id = f.put(None, parent, &name, Some(&body)); f.show(&id) }
            };
        }
        let (id, action) = rest.split_once('/').unwrap_or((&rest, ""));
        if !f.items.contains_key(id) { return err(404, "itemNotFound"); }
        if h.get("if-match").is_some_and(|t| f.items[id].0["eTag"] != t.to_str().unwrap()) { return err(412, "preconditionFailed"); }
        match (m.as_str(), action) {
            ("GET", "content") => f.items[id].1.clone().into_response(),
            ("POST", "createUploadSession") => { assert!(h.contains_key("if-match")); f.session("=", id) }
            ("POST", "children") => { let n = j["name"].as_str().unwrap(); if f.find(id, n).is_some() { return err(409, "nameAlreadyExists"); } let i = f.put(None, id, n, None); f.show(&i) }
            ("PATCH", "") => {
                let (n, to) = (j["name"].as_str().unwrap(), j["parentReference"]["id"].as_str().unwrap());
                if f.find(to, n).is_some_and(|x| x != id) { return err(409, "nameAlreadyExists"); }
                f.set(id, n, to);
                f.show(id)
            }
            _ => panic!("{m} {p}"),
        }
    }

    struct Bench { fake: Shared, cloud: Cloud, link: Link, tmp: PathBuf }
    impl Bench {
        async fn new(name: &str) -> Bench {
            let tmp = std::env::temp_dir().join(format!("silverdoc-test-graph-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&tmp).unwrap();
            let fake: Shared = Default::default();
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", l.local_addr().unwrap());
            { let mut f = fake.lock().unwrap(); f.base = base.clone(); f.put(Some("ROOT"), "", "root", None); f.put(Some("BASE"), "ROOT", "Projet", None); f.put(None, "ROOT", "Ailleurs.txt", Some(b"hors du projet")); }
            let app = Router::new().fallback(serve).with_state(fake.clone());
            tokio::spawn(async move { axum::serve(l, app).await });
            let mut cloud = Cloud::new(&format!("{base}/v1.0"), &base, tmp.join("jeton.json"));
            cloud.http = reqwest::Client::builder().no_proxy().build().unwrap();
            std::fs::write(tmp.join("jeton.json"), json!({"refresh_token": "bon", "client_id": "c", "tenant": "t"}).to_string()).unwrap();
            Bench { fake, cloud, link: Link { drive: "D".into(), item: "BASE".into(), dir: tmp.join("miroir") }, tmp }
        }
        async fn sync(&self) -> Report { sync_link(&self.cloud, &self.link).await.unwrap() }
        fn at(&self, p: &str) -> PathBuf { self.link.dir.join(p) }
        fn read(&self, p: &str) -> String { std::fs::read_to_string(self.at(p)).unwrap_or_else(|e| format!("({e})")) }
        fn write(&self, p: &str, t: &str) { std::fs::create_dir_all(self.at(p).parent().unwrap()).unwrap(); std::fs::write(self.at(p), t).unwrap(); }
        fn local(&self) -> BTreeMap<String, String> { let mut m = BTreeMap::new(); walk(&self.link.dir, "", &mut m).unwrap(); m.into_iter().map(|(p, l)| { let t = if l.folder { String::new() } else { self.read(&p) }; (p, t) }).collect() }
        /// Les deux côtés sont identiques, et un passage de plus ne fait rien.
        async fn settled(&self) { assert_eq!(self.local(), self.far().tree()); assert_eq!(self.sync().await, Report::default()); }
        fn far(&self) -> std::sync::MutexGuard<'_, Fake> { self.fake.lock().unwrap() }
    }

    #[tokio::test]
    async fn both_sides_end_up_the_same() {
        let b = Bench::new("base").await;
        let (copil, cr, empty) = { let mut f = b.far(); let d = f.put(None, "BASE", "Comité", None); let c = f.put(None, &d, "CR 1.txt", Some(b"un")); let v = f.put(None, "BASE", "Vide.txt", Some(b"")); (d, c, v) };
        assert_eq!(b.sync().await, Report { down: 2, ..Default::default() });
        assert_eq!(b.read("Comité/CR 1.txt"), "un");
        assert_eq!(local_of(&b.at("Comité/CR 1.txt")).unwrap().mtime / 1000, 1_767_323_045, "date de Teams gardée");
        b.settled().await;
        // Modifié ici, créé ici : dossiers, fichier vide, gros fichier en plusieurs morceaux ; temporaires laissés
        b.write("Comité/CR 1.txt", "un, corrigé ici");
        b.write("Neuf/Sous/à & b.txt", "neuf");
        b.write("Neuf/rien.txt", "");
        b.write("gros.bin", &"x".repeat(CHUNK + 5));
        b.write("~$CR 1.txt", "verrou");
        b.write("Comité/x.tmp", "temporaire");
        assert_eq!(b.sync().await, Report { up: 4, ..Default::default() });
        assert_eq!(b.far().tree()["Comité/CR 1.txt"], "un, corrigé ici");
        b.settled().await;
        // Modifié, renommé et déplacé là-bas
        { let mut f = b.far(); f.write(&cr, "deux"); f.set(&copil, "Copil", "BASE"); f.set(&empty, "Vide.txt", &copil); }
        let r = b.sync().await;
        assert_eq!((r.moved, r.conflicts, b.read("Copil/CR 1.txt")), (2, 0, "deux".into()));
        b.settled().await;
        // Renommé et déplacé ici : même élément là-bas, son historique est gardé
        std::fs::rename(b.at("Copil"), b.at("Pilotage")).unwrap();
        std::fs::create_dir(b.at("Archives")).unwrap();
        std::fs::rename(b.at("Pilotage/CR 1.txt"), b.at("Archives/CR 01.txt")).unwrap();
        assert_eq!(b.sync().await, Report { moved: 2, ..Default::default() });
        { let f = b.far(); assert_eq!((f.path(&copil), f.path(&cr)), ("Pilotage".into(), "Archives/CR 01.txt".into())); }
        b.settled().await;
        // Repère périmé : tout est relu, rien n'est retéléchargé ni doublé
        b.far().gone = true;
        b.settled().await;
        // Dossier relié supprimé : rien ne bouge ici
        b.far().remove("BASE");
        assert!(sync_link(&b.cloud, &b.link).await.is_err());
        assert_eq!(b.read("Archives/CR 01.txt"), "deux");
        std::fs::remove_dir_all(&b.tmp).unwrap();
    }

    #[tokio::test]
    async fn nothing_is_ever_lost() {
        let b = Bench::new("conflit").await;
        let ids: Vec<String> = { let mut f = b.far(); ["A.txt", "B.txt", "C.txt", "D.txt"].iter().map(|n| f.put(None, "BASE", n, Some(b"depart"))).collect() };
        b.write("A.txt", "autre fichier du même nom");
        b.write("B.txt", "depart");
        // Premier passage : même contenu reconnu, contenu différent gardé à côté
        assert_eq!(b.sync().await, Report { down: 3, up: 1, conflicts: 1, ..Default::default() });
        assert_eq!((b.read("A.txt"), b.read("A (version de ce poste).txt")), ("depart".into(), "autre fichier du même nom".into()));
        b.settled().await;
        // Modifié des deux côtés
        b.write("B.txt", "ici");
        b.far().write(&ids[1], "ailleurs");
        let r = b.sync().await;
        assert_eq!((r.conflicts, b.read("B.txt"), b.read("B (version de ce poste).txt")), (1, "ailleurs".into(), "ici".into()));
        b.settled().await;
        // Supprimé là-bas : mis de côté ici, ou renvoyé s'il a été modifié ici
        b.write("D.txt", "modifié ici");
        { let mut f = b.far(); f.remove(&ids[2]); f.remove(&ids[3]); }
        let r = b.sync().await;
        assert_eq!((r.set_aside, r.up, b.at("C.txt").exists(), b.far().tree()["D.txt"].clone()), (1, 1, false, "modifié ici".into()));
        assert_eq!(std::fs::read_dir(b.at(".corbeille")).unwrap().count(), 1);
        b.settled().await;
        // Supprimé ici : jamais supprimé là-bas, il revient
        std::fs::remove_file(b.at("A.txt")).unwrap();
        assert_eq!(b.sync().await.down, 1);
        b.settled().await;
        // Ouvert dans Word ici : la nouvelle version attend
        b.write("~$A.txt", "\u{4}Nico");
        b.far().write(&ids[0], "plus tard");
        let r = b.sync().await;
        assert_eq!((r.waiting, b.read("A.txt")), (1, "depart".into()));
        std::fs::remove_file(b.at("~$A.txt")).unwrap();
        let r = b.sync().await;
        assert_eq!((r.down, b.read("A.txt")), (1, "plus tard".into()));
        b.settled().await;
        // Un nom piégé ne sort jamais du dossier
        b.far().put(None, "BASE", "../dehors.txt", Some(b"x"));
        b.sync().await;
        assert!(!b.tmp.join("dehors.txt").exists());
        std::fs::remove_dir_all(&b.tmp).unwrap();
    }

    #[tokio::test]
    async fn an_expired_sign_in_stops_everything() {
        let b = Bench::new("jeton").await;
        assert!(b.cloud.call(Method::GET, "https://exemple.invalid/x", None, None).await.unwrap_err().to_string().contains("Adresse inattendue"));
        std::fs::write(b.tmp.join("jeton.json"), json!({"refresh_token": "perime", "client_id": "c", "tenant": "t"}).to_string()).unwrap();
        assert!(sync_link(&b.cloud, &b.link).await.unwrap_err().to_string().contains("reconnectez-vous"));
        assert!(!b.cloud.signed_in());
        std::fs::remove_dir_all(&b.tmp).unwrap();
    }
}

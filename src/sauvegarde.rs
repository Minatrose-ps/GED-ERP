//! Sauvegarde automatique de la base et de la configuration dans un dossier choisi par
//! l'utilisateur (en général son OneDrive).
//!
//! La base de travail reste dans le dossier de données local : une base SQLite ouverte dans un
//! dossier synchronisé peut être abîmée ou dédoublée par la synchronisation. On dépose donc dans
//! le dossier choisi une copie complète et vérifiée, jamais ouverte par SilverDoc :
//!
//! ```text
//! <dossier choisi>/SilverDoc/<nom du PC>/
//!     SilverDoc-base.db          dernière sauvegarde
//!     configuration.json         réglages et préférences, lisibles
//!     informations.json          date, poste, empreinte
//!     historique/                une copie par jour d'utilisation
//! ```
//!
//! Le réglage lui-même (`sauvegarde.json`) est à côté de la base locale, pas dedans : restaurer
//! une base venant d'un autre poste ne change pas l'emplacement choisi sur celui-ci.
use crate::api::{AppState, R, bad};
use crate::db::{self, Db};
use axum::{Json, Router, extract::{Query, State}, routing::{get, post, put}};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::hash::Hasher;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const BASE: &str = "SilverDoc-base.db";
const PREFS: &str = "prefs_poste";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/backup", get(etat).put(regler))
        .route("/api/backup/now", post(maintenant))
        .route("/api/backup/list", get(liste))
        .route("/api/backup/restore", post(restaurer_route))
        .route("/api/backup/prefs", put(prefs))
}

// ---------- Réglage (propre au poste) ----------

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Conf {
    /// Dossier choisi ; vide = sauvegarde externe désactivée
    pub dossier: String,
    /// Délai minimal entre deux sauvegardes
    pub minutes: u64,
    /// Nombre de copies gardées dans `historique/`
    pub garder: usize,
    /// Identifie cette installation : une réinstallation n'écrase pas la sauvegarde précédente
    pub installation: String,
    pub derniere: Option<Derniere>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Derniere { pub date: String, pub taille: u64, pub empreinte: String }

impl Default for Conf {
    fn default() -> Self { Conf { dossier: String::new(), minutes: 15, garder: 30, installation: String::new(), derniere: None } }
}

fn conf_path(base: &Path) -> PathBuf { base.with_file_name("sauvegarde.json") }

fn lire_conf(base: &Path) -> Conf {
    std::fs::read(conf_path(base)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn ecrire_conf(base: &Path, c: &Conf) -> Result<(), String> {
    ecrire(&conf_path(base), &serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?)
}

/// Écrit un fichier en entier sous un nom temporaire, puis le met en place : jamais de fichier à moitié écrit.
fn ecrire(cible: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = tmp_de(cible);
    let go = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()
    };
    go().map_err(|e| format!("Écriture de {} impossible : {e}", cible.display()))?;
    deplacer(&tmp, cible)
}

fn tmp_de(p: &Path) -> PathBuf {
    let mut n = p.file_name().unwrap_or_default().to_os_string();
    n.push(".tmp");
    p.with_file_name(n)
}

/// Renomme (en remplaçant). OneDrive ou l'antivirus peut tenir le fichier un instant : quelques essais.
fn deplacer(de: &Path, vers: &Path) -> Result<(), String> {
    let mut err = None;
    for essai in 0..5 {
        if essai > 0 { std::thread::sleep(Duration::from_millis(300 * essai)); }
        match std::fs::rename(de, vers) { Ok(()) => return Ok(()), Err(e) => err = Some(e) }
    }
    Err(format!("Mise en place de {} impossible : {}", vers.display(), err.map(|e| e.to_string()).unwrap_or_default()))
}

/// Chemin de la base ouverte (None pour une base en mémoire).
fn chemin_base(c: &Connection) -> Option<PathBuf> { c.path().filter(|p| !p.is_empty()).map(PathBuf::from) }

fn base_de(s: &AppState) -> R<PathBuf> {
    chemin_base(&s.db.lock().unwrap()).ok_or_else(|| bad("Base en mémoire : pas de sauvegarde"))
}

fn poste() -> String {
    let n = ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|v| std::env::var(v).ok()).unwrap_or_default();
    crate::fichiers::safe_name(if n.trim().is_empty() { "Mon poste" } else { &n })
}

/// Dossier « SilverDoc » dans l'emplacement choisi (ou l'emplacement lui-même s'il porte déjà ce nom).
fn racine(dossier: &Path) -> PathBuf {
    if dossier.file_name().is_some_and(|n| n.eq_ignore_ascii_case("SilverDoc")) { dossier.to_path_buf() } else { dossier.join("SilverDoc") }
}

/// Dossiers OneDrive du poste (variables posées par OneDrive), professionnel d'abord.
fn onedrives() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    for k in ["OneDriveCommercial", "OneDrive", "OneDriveConsumer"] {
        if let Some(p) = std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_dir()) { if !v.contains(&p) { v.push(p); } }
    }
    v
}

fn dans(p: &Path, parent: &Path) -> bool {
    let low = |x: &Path| PathBuf::from(x.to_string_lossy().to_lowercase());
    low(p).starts_with(low(parent))
}

// ---------- Sauvegarde ----------

/// Une seule sauvegarde ou restauration à la fois.
static VERROU: Mutex<()> = Mutex::new(());
/// Dernière erreur, et compteur de modifications de la base à la dernière sauvegarde réussie.
static SUIVI: Mutex<Suivi> = Mutex::new(Suivi { erreur: None, compteur: None });
struct Suivi { erreur: Option<String>, compteur: Option<u64> }

fn empreinte(p: &Path) -> Result<(String, u64), String> {
    let mut f = std::fs::File::open(p).map_err(|e| format!("Lecture de {} impossible : {e}", p.display()))?;
    #[allow(deprecated)] // SipHash à clés fixes : résultat stable d'un lancement à l'autre
    let mut h = std::hash::SipHasher::new();
    let (mut buf, mut n) = (vec![0u8; 1 << 20], 0u64);
    loop {
        let k = f.read(&mut buf).map_err(|e| format!("Lecture de {} impossible : {e}", p.display()))?;
        if k == 0 { break; }
        h.write(&buf[..k]);
        n += k as u64;
    }
    Ok((format!("{:016x}", h.finish()), n))
}

fn verifier(c: &Connection) -> Result<(), String> {
    let r: String = c.query_row("PRAGMA quick_check(1)", [], |r| r.get(0)).map_err(|e| format!("fichier illisible ({e})"))?;
    if r == "ok" { Ok(()) } else { Err(format!("contenu abîmé ({r})")) }
}

/// Fichier temporaire local, effacé en fin d'opération.
struct Temp(PathBuf);
impl Temp {
    fn new(base: &Path, nom: &str) -> Temp { let _ = std::fs::remove_file(base.with_file_name(nom)); Temp(base.with_file_name(nom)) }
}
impl Drop for Temp {
    fn drop(&mut self) {
        for s in ["", "-journal", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{s}", self.0.display())); }
    }
}

/// Copie cohérente de la base, sans bloquer l'application (seconde connexion, en lecture seule),
/// et sans le jeton GitHub ni les comptes : le dossier choisi peut être partagé.
fn instantane(base: &Path, vers: &Path) -> Result<Value, String> {
    let go = || -> anyhow::Result<Value> {
        let src = Connection::open_with_flags(base, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        src.busy_timeout(Duration::from_secs(20))?;
        db::register_functions(&src)?;
        src.execute("VACUUM INTO ?1", [vers.to_string_lossy()])?;
        let c = Connection::open(vers)?;
        c.execute_batch("PRAGMA secure_delete=ON; DELETE FROM sessions; DELETE FROM users;")?;
        let mut reglages = serde_json::Map::new();
        for r in c.prepare("SELECT key, value FROM settings ORDER BY key")?.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (k, v) = r?;
            reglages.insert(k, serde_json::from_str(&v).unwrap_or(Value::String(v)));
        }
        if let Some(u) = reglages.get_mut("update").and_then(Value::as_object_mut) {
            if u.remove("token").is_some() {
                c.execute("UPDATE settings SET value=?1 WHERE key='update'", [Value::Object(u.clone()).to_string()])?;
            }
        }
        verifier(&c).map_err(|e| anyhow::anyhow!("base locale : {e}"))?;
        Ok(json!({"preferences": reglages.remove(PREFS).unwrap_or(json!({})), "reglages": reglages}))
    };
    go().map_err(|e| format!("Copie de la base impossible : {e}"))
}

fn maintenant_local() -> String {
    Connection::open_in_memory().and_then(|c| c.query_row("SELECT strftime('%Y-%m-%d %H:%M:%S','now','localtime')", [], |r| r.get(0))).unwrap_or_default()
}

/// « 2026-12-22 10:05:00 » ↔ partie datée d'un nom de fichier « 2026-12-22_10-05-00 »
fn date_fichier(d: &str) -> String { d.replace(' ', "_").replace(':', "-") }
fn date_du_nom(n: &str) -> Option<String> {
    let d = n.strip_prefix("SilverDoc-base_")?.strip_suffix(".db")?.get(..19)?;
    let (j, h) = d.split_once('_')?;
    Some(format!("{j} {}", h.replace('-', ":")))
}

fn mtime_local(p: &Path) -> String {
    let s = std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
    Connection::open_in_memory().and_then(|c| c.query_row("SELECT strftime('%Y-%m-%d %H:%M:%S',?1,'unixepoch','localtime')", [s], |r| r.get(0))).unwrap_or_default()
}

fn infos(dir: &Path) -> Value {
    std::fs::read(dir.join("informations.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

/// Fait la sauvegarde. Renvoie false si rien n'a changé depuis la dernière (rien n'est réécrit,
/// donc rien n'est renvoyé sur OneDrive).
fn sauver(base: &Path, poste: &str) -> Result<bool, String> {
    let mut conf = lire_conf(base);
    let dossier = PathBuf::from(&conf.dossier);
    // Ne jamais recréer l'emplacement choisi : s'il manque, OneDrive est arrêté ou le dossier a été déplacé.
    if !dossier.is_dir() { return Err(format!("Dossier de sauvegarde introuvable : {} (OneDrive est-il démarré ?)", conf.dossier)); }
    let dir = racine(&dossier).join(poste);
    let cible = dir.join(BASE);
    let tmp = Temp::new(base, "sauvegarde-en-cours.db");
    let config = instantane(base, &tmp.0)?;
    let (emp, taille) = empreinte(&tmp.0)?;
    let avant = infos(&dir);
    let a_nous = avant["installation"] == conf.installation.as_str();
    if a_nous && avant["empreinte"] == emp.as_str() && std::fs::metadata(&cible).is_ok_and(|m| m.len() == taille) {
        if conf.derniere.is_none() {
            conf.derniere = Some(Derniere { date: avant["date"].as_str().unwrap_or_default().into(), taille, empreinte: emp });
            ecrire_conf(base, &conf)?;
        }
        return Ok(false);
    }

    let histo = dir.join("historique");
    std::fs::create_dir_all(&histo).map_err(|e| format!("Création de {} impossible : {e}", histo.display()))?;
    // La copie arrive entière sous un nom temporaire (ignoré par OneDrive), elle est relue, puis mise en place.
    let depot = tmp_de(&cible);
    std::fs::copy(&tmp.0, &depot).map_err(|e| format!("Copie vers {} impossible : {e}", dir.display()))?;
    if empreinte(&depot)?.0 != emp {
        let _ = std::fs::remove_file(&depot);
        return Err("La copie relue ne correspond pas à la base : sauvegarde abandonnée".into());
    }
    let date = maintenant_local();
    if cible.exists() {
        // Première sauvegarde du jour (ou autre installation) : la précédente part dans l'historique
        let d = avant["date"].as_str().map(String::from).unwrap_or_else(|| mtime_local(&cible));
        if !a_nous || d.get(..10) != date.get(..10) { deplacer(&cible, &libre(&histo, &date_fichier(&d)))?; }
    }
    deplacer(&depot, &cible)?;
    ecrire(&dir.join("informations.json"), json!({"date": date, "poste": poste, "installation": conf.installation, "empreinte": emp, "taille": taille, "version": env!("CARGO_PKG_VERSION"), "compilation": crate::update::BUILD}).to_string().as_bytes())?;
    ecrire(&dir.join("configuration.json"), &serde_json::to_vec_pretty(&config).unwrap_or_default())?;
    let mut olds: Vec<PathBuf> = std::fs::read_dir(&histo).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).and_then(date_du_nom).is_some()).collect()).unwrap_or_default();
    olds.sort();
    for p in olds.iter().take(olds.len().saturating_sub(conf.garder.max(1))) { let _ = std::fs::remove_file(p); }
    conf.derniere = Some(Derniere { date, taille, empreinte: emp });
    ecrire_conf(base, &conf)?;
    Ok(true)
}

/// Nom d'historique libre (deux copies peuvent porter la même date après une réinstallation).
fn libre(histo: &Path, date: &str) -> PathBuf {
    (0..).map(|i| histo.join(if i == 0 { format!("SilverDoc-base_{date}.db") } else { format!("SilverDoc-base_{date}_{i}.db") })).find(|p| !p.exists()).unwrap()
}

/// Sauvegarde si un dossier est choisi ; note le résultat pour l'affichage et le journal.
fn executer(db: &Db) -> Result<bool, String> {
    let _v = VERROU.lock().unwrap_or_else(|e| e.into_inner());
    let (base, compteur) = { let Ok(c) = db.lock(); (chemin_base(&c), c.total_changes()) };
    let Some(base) = base else { return Ok(false) };
    if lire_conf(&base).dossier.is_empty() { return Ok(false); }
    let r = sauver(&base, &poste());
    let mut s = SUIVI.lock().unwrap_or_else(|e| e.into_inner());
    match &r {
        Ok(fait) => {
            if *fait { crate::say!("Sauvegarde externe faite"); }
            s.erreur = None;
            s.compteur = Some(compteur);
        }
        Err(e) => {
            if s.erreur.as_ref() != Some(e) { crate::say!("Sauvegarde externe impossible : {e}"); }
            s.erreur = Some(e.clone());
        }
    }
    r
}

fn a_sauver(db: &Db) -> bool {
    let n = db.lock().unwrap().total_changes();
    SUIVI.lock().unwrap_or_else(|e| e.into_inner()).compteur != Some(n)
}

/// Tâche de fond : au démarrage, puis après chaque modification (au plus une fois par délai choisi).
pub async fn surveiller(db: Db) {
    tokio::time::sleep(Duration::from_secs(15)).await;
    let Some(base) = chemin_base(&db.lock().unwrap()) else { return };
    let mut dernier: Option<Instant> = None;
    loop {
        let conf = lire_conf(&base);
        let echec = SUIVI.lock().unwrap_or_else(|e| e.into_inner()).erreur.is_some();
        let delai = Duration::from_secs(60 * if echec { conf.minutes.min(5) } else { conf.minutes });
        if !conf.dossier.is_empty() && dernier.is_none_or(|t| t.elapsed() >= delai) && a_sauver(&db) {
            let d = db.clone();
            let _ = tokio::task::spawn_blocking(move || executer(&d)).await;
            dernier = Some(Instant::now());
        }
        tokio::time::sleep(Duration::from_secs(20)).await;
    }
}

/// Dernière sauvegarde avant l'arrêt. Attente limitée : un dossier qui ne répond pas ne bloque pas la fermeture.
pub fn a_la_fermeture(db: &Db) {
    if !a_sauver(db) { return; }
    let (tx, rx) = std::sync::mpsc::channel();
    let d = db.clone();
    std::thread::spawn(move || { let _ = executer(&d); let _ = tx.send(()); });
    let _ = rx.recv_timeout(Duration::from_secs(60));
}

// ---------- Restauration ----------

/// Sauvegardes présentes dans un dossier, tous postes confondus, la plus récente d'abord.
fn lister(dossier: &Path) -> Vec<Value> {
    let mut out = vec![];
    for e in std::fs::read_dir(racine(dossier)).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
        let (dir, poste) = (e.path(), e.file_name().to_string_lossy().to_string());
        let mut add = |p: PathBuf, date: String, actuelle: bool| {
            let taille = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            out.push(json!({"chemin": p.to_string_lossy(), "poste": poste, "date": date, "taille": taille, "actuelle": actuelle}));
        };
        let b = dir.join(BASE);
        if b.is_file() { let d = infos(&dir)["date"].as_str().map(String::from).unwrap_or_else(|| mtime_local(&b)); add(b, d, true); }
        for f in std::fs::read_dir(dir.join("historique")).into_iter().flatten().flatten() {
            if let Some(d) = date_du_nom(&f.file_name().to_string_lossy()) { add(f.path(), d, false); }
        }
    }
    out.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
    out
}

/// Remplace le contenu de la base par celui de la sauvegarde. Tout est préparé et vérifié sur une
/// copie locale ; la base actuelle est d'abord copiée dans `backups/` (« avant-restauration »).
/// Renvoie les préférences d'affichage enregistrées.
fn restaurer(db: &Db, src: &Path) -> Result<Value, String> {
    let _v = VERROU.lock().unwrap_or_else(|e| e.into_inner());
    let base = chemin_base(&db.lock().unwrap()).ok_or("Base en mémoire")?;
    let tmp = Temp::new(&base, "restauration-en-cours.db");
    std::fs::copy(src, &tmp.0).map_err(|e| format!("Lecture de la sauvegarde impossible : {e} (OneDrive est-il connecté ?)"))?;
    let neuf = Connection::open(&tmp.0).map_err(|e| e.to_string())?;
    verifier(&neuf).map_err(|e| format!("Cette sauvegarde est inutilisable : {e}. Votre base n'a pas été modifiée."))?;
    db::preparer(&neuf).map_err(|e| format!("{e}. Votre base n'a pas été modifiée."))?;
    let go = || -> anyhow::Result<Value> {
        let prefs: Option<String> = neuf.query_row("SELECT value FROM settings WHERE key=?1", [PREFS], |r| r.get(0)).optional()?;
        let Ok(mut c) = db.lock();
        // Les comptes et la connexion au dépôt GitHub (jeton) de ce poste sont conservés
        neuf.execute("ATTACH ?1 AS poste", [base.to_string_lossy()])?;
        neuf.execute_batch("DELETE FROM sessions; DELETE FROM users; INSERT INTO users SELECT * FROM poste.users; INSERT INTO sessions SELECT * FROM poste.sessions; DETACH poste;")?;
        let maj: Option<String> = c.query_row("SELECT value FROM settings WHERE key='update'", [], |r| r.get(0)).optional()?;
        if let Some(m) = maj {
            neuf.execute("INSERT INTO settings(key, value) VALUES ('update', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [m])?;
        }
        db::backup(&c, &base.to_string_lossy(), "avant-restauration")?;
        // Une seule transaction : tout ou rien
        rusqlite::backup::Backup::new(&neuf, &mut c)?.run_to_completion(i32::MAX, Duration::from_millis(50), None)?;
        Ok(prefs.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or(json!({})))
    };
    let r = go().map_err(|e| format!("Restauration impossible : {e}"));
    drop(neuf);
    if r.is_ok() {
        SUIVI.lock().unwrap_or_else(|e| e.into_inner()).compteur = None;
        crate::say!("Base restaurée depuis {}", src.display());
    }
    r
}

// ---------- API ----------

async fn etat(State(s): State<AppState>) -> R<Json<Value>> {
    let base = base_de(&s)?;
    let c = lire_conf(&base);
    let ods = onedrives();
    let d = PathBuf::from(&c.dossier);
    Ok(Json(json!({
        "dossier": c.dossier, "minutes": c.minutes, "garder": c.garder, "derniere": c.derniere, "poste": poste(),
        "destination": if c.dossier.is_empty() { Value::Null } else { json!(racine(&d).join(poste()).to_string_lossy()) },
        "dans_onedrive": ods.iter().any(|o| dans(&d, o)),
        "onedrives": ods.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>(),
        "local": base.to_string_lossy(),
        "erreur": if c.dossier.is_empty() { None } else { SUIVI.lock().unwrap().erreur.clone() },
        "a_faire": a_sauver(&s.db),
    })))
}

#[derive(Deserialize)]
struct ConfIn { dossier: Option<String>, minutes: Option<u64>, garder: Option<usize> }

async fn regler(State(s): State<AppState>, Json(b): Json<ConfIn>) -> R<Json<Value>> {
    let base = base_de(&s)?;
    {
        let _v = VERROU.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = lire_conf(&base);
        if let Some(d) = b.dossier {
            let d = d.trim().trim_matches('"').to_string();
            if !d.is_empty() {
                let p = Path::new(&d);
                if !p.is_absolute() { return Err(bad("Indiquez un chemin complet, par exemple C:\\Users\\vous\\OneDrive")); }
                if !p.is_dir() { return Err(bad(format!("Dossier introuvable : {d}"))); }
                if base.parent().is_some_and(|l| dans(p, l)) { return Err(bad("Ce dossier est celui des données de SilverDoc : choisissez-en un autre, dans votre OneDrive")); }
            }
            if d != c.dossier { c.derniere = None; c.dossier = d; }
        }
        if let Some(m) = b.minutes { c.minutes = m.clamp(5, 24 * 60); }
        if let Some(g) = b.garder { c.garder = g.clamp(5, 365); }
        if c.installation.is_empty() {
            c.installation = s.db.lock().unwrap().query_row("SELECT lower(hex(randomblob(8)))", [], |r| r.get(0))?;
        }
        ecrire_conf(&base, &c).map_err(bad)?;
        let mut v = SUIVI.lock().unwrap();
        v.erreur = None;
        v.compteur = None;
    }
    etat(State(s)).await
}

async fn maintenant(State(s): State<AppState>) -> R<Json<Value>> {
    if lire_conf(&base_de(&s)?).dossier.is_empty() { return Err(bad("Choisissez d'abord un dossier de sauvegarde")); }
    let db = s.db.clone();
    let fait = tokio::task::spawn_blocking(move || executer(&db)).await?.map_err(bad)?;
    Ok(Json(json!({"fait": fait})))
}

#[derive(Deserialize)]
struct ListeIn { #[serde(default)] dossier: String }

async fn liste(State(s): State<AppState>, Query(q): Query<ListeIn>) -> R<Json<Value>> {
    let d = if q.dossier.trim().is_empty() { lire_conf(&base_de(&s)?).dossier } else { q.dossier.trim().to_string() };
    if d.is_empty() { return Ok(Json(json!([]))); }
    Ok(Json(json!(tokio::task::spawn_blocking(move || lister(Path::new(&d))).await?)))
}

#[derive(Deserialize)]
struct RestaurerIn { chemin: String }

async fn restaurer_route(State(s): State<AppState>, Json(b): Json<RestaurerIn>) -> R<Json<Value>> {
    let d = lire_conf(&base_de(&s)?).dossier;
    let db = s.db.clone();
    let prefs = tokio::task::spawn_blocking(move || {
        // Seulement une sauvegarde de la liste, pas un fichier quelconque
        if d.is_empty() || !lister(Path::new(&d)).iter().any(|x| x["chemin"] == b.chemin.as_str()) { return Err("Sauvegarde introuvable".to_string()); }
        restaurer(&db, Path::new(&b.chemin))
    }).await?.map_err(bad)?;
    Ok(Json(json!({"ok": true, "prefs": prefs})))
}

/// Préférences d'affichage du poste (thème, menu…), gardées par le navigateur : recopiées dans la
/// base pour faire partie de la sauvegarde. Écrites seulement si elles ont changé.
async fn prefs(State(s): State<AppState>, Json(b): Json<Value>) -> R<Json<Value>> {
    if !b.is_object() { return Err(bad("Objet attendu")); }
    let c = s.db.lock().unwrap();
    let n = c.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE value<>excluded.value",
        [PREFS, &b.to_string()],
    )?;
    Ok(Json(json!({"change": n > 0})))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Essai { dir: PathBuf, db: Db, base: PathBuf, od: PathBuf }
    impl Drop for Essai { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

    fn essai(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("sd-sauv-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (data, od) = (dir.join("données"), dir.join("OneDrive - Société"));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&od).unwrap();
        let base = data.join("silverdoc.db");
        let db = db::open(&base.to_string_lossy()).unwrap();
        db::seed(&db.lock().unwrap()).unwrap();
        ecrire_conf(&base, &Conf { dossier: od.to_string_lossy().into(), installation: "a".into(), garder: 2, ..Default::default() }).unwrap();
        Essai { dir, db, base, od }
    }
    fn page(db: &Db, t: &str) { db.lock().unwrap().execute("INSERT INTO pages(space_id, title) VALUES (1, ?1)", [t]).unwrap(); }
    fn a_page(c: &Connection, t: &str) -> bool { c.query_row("SELECT COUNT(*) FROM pages WHERE title=?1", [t], |r| r.get::<_, i64>(0)).unwrap() == 1 }

    #[test]
    fn saves_only_when_changed_and_without_token() {
        let e = essai("copie");
        e.db.lock().unwrap().execute("INSERT INTO settings(key, value) VALUES ('update', '{\"repo\":\"a/b\",\"token\":\"github_pat_SECRET\"}')", []).unwrap();
        e.db.lock().unwrap().execute_batch("INSERT INTO users(id, name, password) VALUES (1, 'Nico', 'argon-EMPREINTE'); INSERT INTO sessions(token, user_id) VALUES ('session-EMPREINTE', 1);").unwrap();
        page(&e.db, "Une");
        assert!(sauver(&e.base, "PC").unwrap());
        assert!(!sauver(&e.base, "PC").unwrap(), "rien n'a changé : rien n'est réécrit");
        let dir = e.od.join("SilverDoc/PC");
        for f in [BASE, "configuration.json", "informations.json"] {
            let b = std::fs::read(dir.join(f)).unwrap();
            assert!(!b.windows(17).any(|w| w == b"github_pat_SECRET"), "jeton présent dans {f}");
            assert!(!b.windows(9).any(|w| w == b"EMPREINTE"), "comptes présents dans {f}");
        }
        assert!(std::fs::read_to_string(dir.join("configuration.json")).unwrap().contains("a/b"));
        page(&e.db, "Deux");
        assert!(sauver(&e.base, "PC").unwrap());
        assert!(a_page(&Connection::open(dir.join(BASE)).unwrap(), "Deux"));
        assert_eq!(std::fs::read_dir(dir.join("historique")).unwrap().count(), 0, "même jour : une seule copie");
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.file_name().to_string_lossy().ends_with(".tmp")));
    }

    #[test]
    fn previous_days_and_other_installs_go_to_history() {
        let e = essai("histo");
        let dir = e.od.join("SilverDoc/PC");
        for j in ["2026-01-01", "2026-01-02", "2026-01-03"] {
            page(&e.db, j);
            sauver(&e.base, "PC").unwrap();
            let mut i = infos(&dir);
            i["date"] = json!(format!("{j} 08:00:00"));
            std::fs::write(dir.join("informations.json"), i.to_string()).unwrap();
        }
        page(&e.db, "aujourd'hui");
        sauver(&e.base, "PC").unwrap();
        let l = lister(&e.od);
        let dates: Vec<_> = l.iter().map(|x| x["date"].as_str().unwrap().to_string()).collect();
        assert_eq!(&dates[1..], ["2026-01-03 08:00:00", "2026-01-02 08:00:00"], "les 2 dernières sont gardées");
        // SilverDoc réinstallé sur le même PC (base vide) : l'ancienne sauvegarde n'est pas écrasée
        let mut c = lire_conf(&e.base);
        c.installation = "b".into();
        c.garder = 10;
        ecrire_conf(&e.base, &c).unwrap();
        assert!(sauver(&e.base, "PC").unwrap());
        assert_eq!(lister(&e.od).len(), 4);
    }

    #[test]
    fn missing_folder_is_an_error_and_is_not_created() {
        let e = essai("absent");
        std::fs::remove_dir_all(&e.od).unwrap();
        assert!(sauver(&e.base, "PC").unwrap_err().contains("introuvable"));
        assert!(!e.od.exists());
    }

    #[test]
    fn restores_live_database() {
        let e = essai("restaure");
        page(&e.db, "Avant");
        e.db.lock().unwrap().execute("INSERT INTO settings(key, value) VALUES ('prefs_poste', '{\"theme\":\"doux\"}')", []).unwrap();
        sauver(&e.base, "PC").unwrap();
        page(&e.db, "Après");
        e.db.lock().unwrap().execute("INSERT INTO settings(key, value) VALUES ('update', '{\"token\":\"t\"}')", []).unwrap();
        e.db.lock().unwrap().execute_batch("INSERT INTO users(id, name, password) VALUES (1, 'Nico', 'x'); INSERT INTO sessions(token, user_id) VALUES ('s', 1);").unwrap();
        let src = e.od.join("SilverDoc/PC").join(BASE);
        assert_eq!(restaurer(&e.db, &src).unwrap()["theme"], "doux");
        {
            let c = e.db.lock().unwrap();
            assert!(a_page(&c, "Avant") && !a_page(&c, "Après"));
            assert_eq!(c.query_row("SELECT value FROM settings WHERE key='update'", [], |r| r.get::<_, String>(0)).unwrap(), "{\"token\":\"t\"}");
            assert_eq!(c.query_row("SELECT COUNT(*) FROM sessions JOIN users ON users.id=user_id", [], |r| r.get::<_, i64>(0)).unwrap(), 1, "les comptes du poste restent");
            assert_eq!(c.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0)).unwrap(), "wal");
        }
        page(&e.db, "Suite"); // la base reste utilisable
        let filet = std::fs::read_dir(e.base.with_file_name("backups")).unwrap().flatten().find(|f| f.file_name().to_string_lossy().contains("avant-restauration")).unwrap();
        assert!(a_page(&Connection::open(filet.path()).unwrap(), "Après"), "l'état d'avant est récupérable");
        // Sauvegarde abîmée : refusée, base intacte
        let mut b = std::fs::read(&src).unwrap();
        let n = b.len();
        b[4096..n].fill(7);
        std::fs::write(&src, b).unwrap();
        assert!(restaurer(&e.db, &src).is_err());
        assert!(a_page(&e.db.lock().unwrap(), "Suite"));
    }
}

//! Documents « à la charte » : fiche document (destination, type, valideur, classification,
//! version et historique), espaces projet (site, arborescence du processus) et réglages du
//! template d'export unique (couleurs, images, textes, positions des éléments).
use crate::api::{AppState, R, atomic, bad, locate, not_found, page_row, user_of};
use axum::{Json, Router, extract::{Path, Query, State}, http::HeaderMap, routing::{get, post}};
use crate::db::NEXT_PAGE_ID;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

/// Les 4 processus de la cartographie projet : clé, libellé, couleur.
pub const PROCESSUS: &[(&str, &str, &str)] = &[
    ("lancement", "Lancement", "#f6610e"),
    ("suivi", "Suivi", "#faba00"),
    ("execution", "Exécution", "#00863d"),
    ("surveillance", "Surveillance", "#2980b9"),
];

/// Arborescence créée pour un nouveau projet : (titre, icône, sous-dossiers (titre, icône, sous-dossiers)).
type Node = (&'static str, &'static str, &'static [(&'static str, &'static str)]);
pub const PROCESS_TREE: &[(&str, &str, &[Node])] = &[
    ("lancement", "debut", &[]),
    ("suivi", "kpi", &[
        ("Planification", "planning", &[]),
        ("Comité de pilotage", "groupe", &[("KickOff", "debut"), ("Copil", "groupe"), ("Go / NoGo", "question")]),
    ]),
    ("execution", "engrenage", &[
        ("Analyse", "recherche", &[("Existant", "archive"), ("Cible", "etoile")]),
        ("Intégration", "module", &[("Maquettage", "ecran"), ("Interfaces & Dev", "api")]),
        ("Préparation démarrage", "ok", &[("Infrastructure", "serveur"), ("Documentation & formation", "fichier")]),
    ]),
    ("surveillance", "alerte", &[
        ("Management des risques", "alerte", &[]),
        ("Management des modifications", "sync", &[]),
    ]),
];

pub const CLASSIFICATIONS: &[(&str, &str)] = &[
    ("C1", "Internal / Interne"),
    ("C2", "Restricted / Restreint"),
    ("C3", "Confidential / Confidentiel"),
    ("C4", "Secret"),
];

pub const TYPES_DOC: &[&str] = &[
    "Cahier des charges", "Spécification fonctionnelle", "Spécification technique", "Compte-rendu",
    "Mode opératoire", "Procédure", "Note de cadrage", "Planning", "Plan de tests", "Recette",
    "Présentation", "Documentation", "Ordre du jour", "Note de décision", "Registre des risques",
    "Demande de modification", "Plan de formation",
];

/// Cycle de vie d'un document de projet.
pub const STATUTS: &[&str] = &["Brouillon", "En relecture", "Validé", "Diffusé", "Obsolète"];

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/pages/{id}/doc", get(get_doc).put(put_doc))
        .route("/api/pages/{id}/version", post(new_version))
        .route("/api/spaces/{id}/process-tree", post(add_process_tree))
        .route("/api/settings/template", get(get_template).put(put_template))
        .route("/api/doc-data", get(doc_data))
}

fn proc_info(key: &str) -> Option<(&'static str, &'static str, &'static str)> {
    PROCESSUS.iter().copied().find(|(k, _, _)| *k == key)
}

// ---------- Espaces ----------

pub fn space_meta(c: &Connection, id: i64) -> Value {
    c.query_row("SELECT meta FROM spaces WHERE id=?1", [id], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn folder_content(color: &str, icon: &str, processus: &str, disk: &str) -> String {
    let mut f = json!({"color": color, "icon": icon, "processus": processus});
    if !disk.is_empty() { f["path"] = json!(disk); }
    json!({"blocks": [], "meta": {"deps": [], "tables": []}, "folder": f}).to_string()
}

fn insert_folder(c: &Connection, space: i64, parent: Option<i64>, title: &str, content: &str, author: &str) -> rusqlite::Result<i64> {
    c.prepare_cached(&format!(
        "INSERT INTO pages(id, space_id, parent_id, title, kind, content, created_by, updated_by, position)
         VALUES ({NEXT_PAGE_ID}, ?1, ?2, ?3, 'dossier', ?4, ?5, ?5, (SELECT COALESCE(MAX(position),0)+1 FROM pages WHERE space_id IS ?1 AND parent_id IS ?2))",
    ))?.execute(params![space, parent, title, content, author])?;
    Ok(c.last_insert_rowid())
}

/// Crée les dossiers du processus projet (sans toucher aux dossiers qui existent déjà sous le même nom).
pub fn create_process_tree(c: &Connection, space: i64, author: &str) -> R<usize> {
    let mut n = 0;
    let find = |parent: Option<i64>, title: &str| -> rusqlite::Result<Option<i64>> {
        c.query_row("SELECT id FROM pages WHERE space_id=?1 AND parent_id IS ?2 AND kind='dossier' AND title=?3 COLLATE NOCASE", params![space, parent, title], |r| r.get(0)).optional()
    };
    for (i, (key, icon, subs)) in PROCESS_TREE.iter().enumerate() {
        let (_, label, color) = proc_info(key).unwrap();
        // Sur OneDrive, les dossiers des processus sont numérotés pour garder l'ordre : « 1 - Lancement »…
        let root = match find(None, label)? {
            // Dossier d'un projet créé avant le lien OneDrive : il reçoit son nom numéroté sur disque
            Some(id) => {
                let content: String = c.query_row("SELECT content FROM pages WHERE id=?1", [id], |r| r.get(0))?;
                let mut v: Value = serde_json::from_str(&content).unwrap_or(json!({}));
                if v["folder"].is_object() && v["folder"].get("path").is_none() {
                    v["folder"]["path"] = json!(format!("{} - {label}", i + 1));
                    c.execute("UPDATE pages SET content=?1 WHERE id=?2", params![v.to_string(), id])?;
                }
                id
            }
            None => { n += 1; insert_folder(c, space, None, label, &folder_content(color, icon, key, &format!("{} - {label}", i + 1)), author)? }
        };
        for (title, icon, kids) in subs.iter() {
            let sub = match find(Some(root), title)? {
                Some(id) => id,
                None => { n += 1; insert_folder(c, space, Some(root), title, &folder_content(color, icon, key, ""), author)? }
            };
            for (title, icon) in kids.iter() {
                if find(Some(sub), title)?.is_none() {
                    n += 1;
                    insert_folder(c, space, Some(sub), title, &folder_content(color, icon, key, ""), author)?;
                }
            }
        }
    }
    Ok(n)
}

async fn add_process_tree(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    c.query_row("SELECT id FROM spaces WHERE id=?1", [id], |r| r.get::<_, i64>(0)).map_err(|_| not_found())?;
    let n = atomic(&c, || create_process_tree(&c, id, &user_of(&headers)))?;
    let disk = crate::fichiers::sync_dirs(&c, id).err();
    Ok(Json(json!({"created": n, "disk": disk})))
}

// ---------- Fiche document ----------

fn stored_doc(c: &Connection, id: i64) -> Value {
    c.query_row("SELECT doc FROM pages WHERE id=?1", [id], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn fr_date(c: &Connection, ts: &str) -> String {
    if ts.is_empty() { return String::new(); }
    c.query_row("SELECT strftime('%d/%m/%Y', ?1, 'localtime')", [ts], |r| r.get::<_, Option<String>>(0)).ok().flatten().unwrap_or_else(|| ts.to_string())
}

/// Processus et sous-processus d'une page : le dossier le plus haut marqué d'un processus,
/// puis le dossier juste en dessous sur le chemin de la page (un seul niveau).
fn process_of(c: &Connection, id: i64) -> (String, String) {
    let mut chain = vec![]; // de la page vers la racine
    let mut cur = Some(id);
    while let Some(pid) = cur {
        let Ok((parent, kind, content, title)) = c.query_row("SELECT parent_id, kind, content, title FROM pages WHERE id=?1", [pid], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))) else { break };
        let p = if kind == "dossier" { serde_json::from_str::<Value>(&content).ok().and_then(|v| v["folder"]["processus"].as_str().map(String::from)).unwrap_or_default() } else { String::new() };
        chain.push((title, kind, p));
        cur = parent;
        if chain.len() > 30 { break; }
    }
    chain.reverse(); // racine → page
    process_in(&chain.iter().map(|(t, k, p)| (t.as_str(), k == "dossier", p.as_str())).collect::<Vec<_>>())
}

/// Même chose à partir du chemin déjà connu : (titre, est un dossier, processus) de la racine à la page.
pub fn process_in(chain: &[(&str, bool, &str)]) -> (String, String) {
    let Some(i) = chain.iter().position(|(_, folder, p)| *folder && proc_info(p).is_some()) else { return Default::default() };
    let sub = chain.get(i + 1).filter(|(_, folder, _)| *folder).map(|(t, _, _)| t.to_string()).unwrap_or_default();
    (chain[i].2.to_string(), sub)
}

/// Processus et sous-processus du dossier conseillé par un modèle (« Copil » → Suivi › Comité de pilotage).
fn process_of_target(folder: &str) -> Option<(String, String)> {
    let want = crate::db::fold(folder.trim());
    if want.is_empty() { return None; }
    let is = |t: &str| crate::db::fold(t) == want;
    PROCESS_TREE.iter().find_map(|(key, _, subs)| {
        if is(proc_info(key)?.1) { return Some((key.to_string(), String::new())); }
        subs.iter().find(|(t, _, kids)| is(t) || kids.iter().any(|(k, _)| is(k))).map(|(t, _, _)| (key.to_string(), t.to_string()))
    })
}

/// Champs de suivi d'une fiche, avec leurs valeurs par défaut (`auto` : processus hérité des dossiers).
pub fn summary(d: &Value, meta: &Value, kind: &str, auto: (String, String)) -> Value {
    let s = |k: &str| d[k].as_str().map(str::trim).unwrap_or("");
    let or = |k: &str, def: &str| { let v = s(k); if v.is_empty() { def.to_string() } else { v.to_string() } };
    let type_doc = match kind { "fichier" => "Document", "procedure" => "Mode opératoire", _ if meta["type"] == "projet" => "Cahier des charges", _ => "Documentation" };
    let class = s("classification");
    // Rangé hors des dossiers du processus : le cartouche suit le dossier conseillé par le modèle
    let auto = if auto.0.is_empty() { process_of_target(s("dossier_cible")).unwrap_or(auto) } else { auto };
    json!({
        "type_doc": or("type_doc", type_doc), "version": or("version", "1.0"), "statut": or("statut", "Brouillon"), "valideur": s("valideur"),
        "processus": or("processus", &auto.0), "sous_processus": or("sous_processus", &auto.1),
        "classification": if CLASSIFICATIONS.iter().any(|(k, _)| *k == class) { class } else { "C2" },
    })
}

fn class_label(code: &str) -> String {
    CLASSIFICATIONS.iter().find(|(k, _)| *k == code).map(|(k, l)| format!("{k} - {l}")).unwrap_or_else(|| code.to_string())
}

/// Valeurs effectives de la fiche d'une page (saisies, sinon héritées de l'espace / de l'arborescence).
pub fn resolve_doc(c: &Connection, id: i64) -> R<Value> {
    let mut p = page_row(c, id)?.ok_or_else(not_found)?;
    locate(c, &mut p)?;
    let d = stored_doc(c, id);
    let space = p["space_id"].as_i64().unwrap_or(0);
    let meta = space_meta(c, space);
    let s = |v: &Value, k: &str| v[k].as_str().map(str::trim).unwrap_or("").to_string();
    let or = |a: String, b: String| if a.is_empty() { b } else { a };
    // Un modèle de document Word n'a pas d'espace : son cartouche est celui d'un projet
    let projet = meta["type"] == "projet" || (space == 0 && p["kind"] == "fichier");
    let sum = summary(&d, &meta, p["kind"].as_str().unwrap_or(""), process_of(c, id));
    let (processus, classification) = (s(&sum, "processus"), s(&sum, "classification"));
    let created = fr_date(c, &s(&p, "created_at"));
    let redacteur = or(s(&d, "redacteur"), s(&p, "created_by"));
    let mut history = vec![json!({"date": created, "version": "1.0", "auteur": redacteur, "description": "Création", "pages": ""})];
    for h in d["history"].as_array().into_iter().flatten() {
        let mut h = h.clone();
        h["date"] = json!(fr_date(c, h["date"].as_str().unwrap_or("")));
        history.push(h);
    }
    Ok(json!({
        "page_id": id,
        "title": s(&p, "title"),
        "code": s(&p, "code"),
        "destination": or(s(&d, "destination"), or(s(&meta, "destination"), if projet { "Gestion de projet".into() } else { "Documentation Silver".into() })),
        "type_doc": sum["type_doc"],
        "site": or(s(&d, "site"), s(&meta, "site")),
        "processus": processus,
        "processus_label": proc_info(&processus).map(|x| x.1).unwrap_or(""),
        "sous_processus": sum["sous_processus"],
        "nature": or(s(&d, "nature"), or(s(&meta, "nature"), "Silver".into())),
        "sous_nature": or(s(&d, "sous_nature"), if projet { String::new() } else { s(&p, "module_effectif") }),
        "redacteur": redacteur,
        "last_author": or(s(&p, "updated_by"), s(&p, "created_by")),
        "valideur": sum["valideur"],
        "created": created,
        "updated": fr_date(c, &s(&p, "updated_at")),
        "version": sum["version"],
        "classification": classification,
        "classification_label": class_label(&classification),
        "statut": sum["statut"],
        "history": history,
        "space": c.query_row("SELECT name FROM spaces WHERE id=?1", [space], |r| r.get::<_, String>(0)).unwrap_or_default(),
    }))
}

/// Fiche d'un espace entier (export de tout l'espace).
pub fn resolve_space_doc(c: &Connection, id: i64) -> R<Value> {
    let name: String = c.query_row("SELECT name FROM spaces WHERE id=?1", [id], |r| r.get(0)).map_err(|_| not_found())?;
    let meta = space_meta(c, id);
    let projet = meta["type"] == "projet";
    let s = |k: &str| meta[k].as_str().unwrap_or("").trim().to_string();
    let (mn, mx): (Option<String>, Option<String>) = c.query_row("SELECT MIN(created_at), MAX(updated_at) FROM pages WHERE space_id=?1 AND is_template=0", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let last_by: String = c.query_row("SELECT updated_by FROM pages WHERE space_id=?1 AND is_template=0 ORDER BY updated_at DESC LIMIT 1", [id], |r| r.get(0)).optional()?.unwrap_or_default();
    let created = fr_date(c, &mn.unwrap_or_default());
    let cl = { let x = s("classification"); if x.is_empty() { "C2".to_string() } else { x } };
    Ok(json!({
        "page_id": null, "title": name, "code": "",
        "destination": if s("destination").is_empty() { if projet { "Gestion de projet".to_string() } else { "Documentation Silver".to_string() } } else { s("destination") },
        "type_doc": if s("type_doc").is_empty() { "Documentation".to_string() } else { s("type_doc") },
        "site": s("site"), "processus": "", "processus_label": "", "sous_processus": "",
        "nature": if s("nature").is_empty() { "Silver".to_string() } else { s("nature") }, "sous_nature": name,
        "redacteur": last_by, "last_author": last_by, "valideur": s("valideur"),
        "created": created, "updated": fr_date(c, &mx.unwrap_or_default()),
        "version": if s("version").is_empty() { "1.0".to_string() } else { s("version") },
        "classification": cl, "classification_label": class_label(&cl),
        "history": [{"date": created, "version": "1.0", "auteur": last_by, "description": "Création", "pages": ""}],
        "space": name,
    }))
}

async fn get_doc(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let resolved = resolve_doc(&c, id)?;
    let classes: Vec<Value> = CLASSIFICATIONS.iter().map(|(k, l)| json!({"code": k, "label": l})).collect();
    let procs: Vec<Value> = PROCESSUS.iter().map(|(k, l, col)| json!({"key": k, "label": l, "color": col})).collect();
    Ok(Json(json!({"doc": stored_doc(&c, id), "resolved": resolved, "classifications": classes, "processus": procs, "types": TYPES_DOC, "statuts": STATUTS})))
}

const DOC_FIELDS: &[&str] = &["destination", "type_doc", "nature", "sous_nature", "valideur", "classification", "version", "processus", "sous_processus", "site", "redacteur", "statut", "dossier_cible", "icon"];

/// Écrit les champs donnés de la fiche (un champ vide revient à la valeur par défaut). Sert aussi à l'import.
pub fn merge_doc(c: &Connection, id: i64, b: &Value) -> R<()> {
    let mut d = stored_doc(c, id);
    for k in DOC_FIELDS {
        if let Some(v) = b.get(*k) {
            let v = v.as_str().map(String::from).unwrap_or_else(|| if v.is_null() { String::new() } else { v.to_string() });
            let v = v.trim().trim_start_matches(if *k == "version" { ['V', 'v'] } else { ['\0', '\0'] }).chars().take(200).collect::<String>();
            // Libellés acceptés : « Exécution » → execution, « C2 - Restricted » → C2
            let v = match *k {
                "processus" => PROCESSUS.iter().find(|(key, l, _)| crate::db::fold(&v) == *key || crate::db::fold(&v) == crate::db::fold(l)).map(|x| x.0.to_string()).unwrap_or_default(),
                "classification" => v.get(..2).map(str::to_uppercase).filter(|x| CLASSIFICATIONS.iter().any(|(c, _)| c == x)).unwrap_or_default(),
                _ => v,
            };
            if v.is_empty() { d.as_object_mut().unwrap().remove(*k); } else { d[*k] = json!(v); }
        }
    }
    if c.execute("UPDATE pages SET doc=?1 WHERE id=?2", params![d.to_string(), id])? == 0 { return Err(not_found()); }
    Ok(())
}

async fn put_doc(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<Value>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    merge_doc(&c, id, &b)?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
struct VersionIn {
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    pages: String,
    /// Document Word : garder une copie de la version précédente dans _Versions
    #[serde(default = "yes")]
    keep_copy: bool,
}

fn yes() -> bool { true }

/// « Nouvelle version » : ajoute une ligne à l'historique des modifications et change la version.
async fn new_version(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap, Json(b): Json<VersionIn>) -> R<Json<Value>> {
    let v = b.version.trim().trim_start_matches(['V', 'v']).to_string();
    if v.is_empty() || v.len() > 20 { return Err(bad("Numéro de version obligatoire (ex. 1.1)")); }
    if b.description.trim().is_empty() { return Err(bad("Décrivez ce qui change dans cette version")); }
    let c = s.db.lock().unwrap();
    let mut d = stored_doc(&c, id);
    let now: String = c.query_row("SELECT datetime('now')", [], |r| r.get(0))?;
    let entry = json!({"date": now, "version": v, "auteur": user_of(&headers), "description": b.description.trim(), "pages": b.pages.trim()});
    match d["history"].as_array_mut() { Some(a) => a.push(entry), None => d["history"] = json!([entry]) }
    d["version"] = json!(v);
    if c.execute("UPDATE pages SET doc=?1 WHERE id=?2", params![d.to_string(), id])? == 0 { return Err(not_found()); }
    // Document Word d'un projet : le cartouche et l'historique sont écrits dans le fichier
    let file = crate::fichiers::on_new_version(&c, id, b.keep_copy);
    Ok(Json(json!({"ok": true, "version": v, "file": file})))
}

// ---------- Template d'export ----------

pub fn default_template() -> Value {
    json!({
        "name": "Cahier des charges",
        "colors": {"rouge": "#e30613", "navy": "#1f3a68", "bleu": "#156082", "lancement": "#f6610e", "suivi": "#faba00", "execution": "#00863d", "surveillance": "#2980b9"},
        "images": {"cover": null, "logo": null, "logo_header": null, "wmip": null, "lisere": null},
        "texts": {
            "org1": "Hutchinson", "org2": "Information systems",
            "property": "This document is the property of Hutchinson S.A. – Do not reproduce without authorization.",
            "processus": "Processus",
            "l_author": "Last Author", "l_valid": "Validated by", "l_created": "Creation date", "l_updated": "Update date", "l_version": "Version", "l_class": "Classification",
            "historique": "Historique des modifications", "sommaire": "Table des matières"
        },
        "layout": default_layout(),
    })
}

/// Position (mm depuis le coin haut gauche de la feuille A4) et taille de chaque élément déplaçable.
pub fn default_layout() -> Value {
    json!({
        "cover_img": {"h": 152},
        "c_type": {"x": 24, "y": 163, "fs": 13},
        "c_title": {"x": 24, "y": 176, "w": 166, "fs": 26},
        "c_info": {"x": 62, "y": 204, "w": 128},
        "c_logo": {"x": 14, "y": 274, "w": 72},
        "header": {"x": 12, "y": 8, "w": 188, "h": 33},
        "body": {"top": 52, "bottom": 26, "left": 20, "right": 16, "fs": 10.5},
        "f_doc": {"x": 14, "y": 281},
        "f_num": {"x": 150, "y": 280.5},
        "f_logo": {"x": 172, "y": 279.5, "w": 26},
        "f_prop": {"x": 14, "y": 287, "w": 184},
        "f_line": {"y": 279}
    })
}

pub fn load_template(c: &Connection) -> Value {
    let mut t = default_template();
    let saved = c.query_row("SELECT value FROM settings WHERE key='template_cdc'", [], |r| r.get::<_, String>(0)).optional().ok().flatten()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
    if let Some(Value::Object(m)) = saved {
        // Fusion à deux niveaux : une clé ajoutée dans une version future garde sa valeur par défaut
        for (k, v) in m {
            match (t.get_mut(&k), v) {
                (Some(Value::Object(dst)), Value::Object(src)) => for (k2, v2) in src {
                    match (dst.get_mut(&k2), v2) {
                        (Some(Value::Object(d3)), Value::Object(s3)) => for (k3, v3) in s3 { d3.insert(k3, v3); },
                        (_, v2) => { dst.insert(k2, v2); }
                    }
                },
                (_, v) => { t[k] = v; }
            }
        }
    }
    t
}

/// Adresse de chaque image : celle choisie par l'utilisateur, sinon l'image par défaut embarquée.
pub fn image_urls(t: &Value) -> Value {
    let def = [("cover", "/tpl/couverture.jpg"), ("logo", "/tpl/logo-hutchinson.png"), ("logo_header", "/tpl/logo-itpss.png"), ("wmip", "/tpl/we-make-it-possible.png"), ("lisere", "/tpl/lisere.png")];
    let mut m = serde_json::Map::new();
    for (k, d) in def {
        m.insert(k.into(), json!(t["images"][k].as_i64().map(|id| format!("/api/images/{id}")).unwrap_or_else(|| d.to_string())));
    }
    Value::Object(m)
}

async fn get_template(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let t = load_template(&c);
    Ok(Json(json!({"template": t, "urls": image_urls(&t), "default": default_template()})))
}

async fn put_template(State(s): State<AppState>, Json(b): Json<Value>) -> R<Json<Value>> {
    if !b.is_object() || !b["layout"].is_object() { return Err(bad("Format du template invalide")); }
    let txt = b.to_string();
    if txt.len() > 256 * 1024 { return Err(bad("Template trop volumineux")); }
    let c = s.db.lock().unwrap();
    c.execute("INSERT INTO settings(key, value) VALUES ('template_cdc', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [txt])?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
struct DataQ {
    page: Option<i64>,
    space: Option<i64>,
}

/// Tout ce qu'il faut à l'impression : fiche résolue + template.
async fn doc_data(State(s): State<AppState>, Query(q): Query<DataQ>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let doc = match (q.page, q.space) {
        (Some(p), _) => resolve_doc(&c, p)?,
        (None, Some(sp)) => resolve_space_doc(&c, sp)?,
        _ => return Err(bad("page ou space attendu")),
    };
    let t = load_template(&c);
    Ok(Json(json!({"doc": doc, "template": t, "urls": image_urls(&t)})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_tree_and_doc_sheet() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        c.execute("INSERT INTO spaces(name, meta) VALUES ('Migration CYCLING', '{\"type\":\"projet\",\"site\":\"DCI / BRI\"}')", []).unwrap();
        let sp = c.last_insert_rowid();
        let n = create_process_tree(&c, sp, "Nico").unwrap();
        assert_eq!(n, 4 + 2 + 3 + 3 + 6 + 2);
        // Relancer ne recrée rien
        assert_eq!(create_process_tree(&c, sp, "Nico").unwrap(), 0);
        let cible: i64 = c.query_row("SELECT id FROM pages WHERE title='Cible'", [], |r| r.get(0)).unwrap();
        c.execute("INSERT INTO pages(space_id, parent_id, title, kind, created_by) VALUES (?1, ?2, 'Facturation', 'libre', 'Nico')", params![sp, cible]).unwrap();
        let p = c.last_insert_rowid();
        let d = resolve_doc(&c, p).unwrap();
        assert_eq!(d["processus"], "execution");
        assert_eq!(d["sous_processus"], "Analyse");
        assert_eq!(d["site"], "DCI / BRI");
        assert_eq!(d["destination"], "Gestion de projet");
        assert_eq!(d["type_doc"], "Cahier des charges");
        assert_eq!(d["version"], "1.0");
        assert_eq!(d["history"].as_array().unwrap().len(), 1);
        merge_doc(&c, p, &json!({"processus": "Surveillance", "classification": "c3 - Confidential", "valideur": "R. Morin", "version": "V2.1"})).unwrap();
        let d = resolve_doc(&c, p).unwrap();
        assert_eq!((d["processus"].as_str(), d["classification"].as_str(), d["version"].as_str()), (Some("surveillance"), Some("C3"), Some("2.1")));
        // Hors des dossiers du processus : celui du dossier conseillé par le modèle, tant que le document n'est pas rangé
        c.execute("INSERT INTO pages(space_id, title, kind, doc) VALUES (?1, 'Plan de formation', 'fichier', '{\"dossier_cible\":\"Documentation & formation\"}')", [sp]).unwrap();
        let p = c.last_insert_rowid();
        let proc = |p| { let d = resolve_doc(&c, p).unwrap(); (d["processus"].as_str().unwrap().to_string(), d["sous_processus"].as_str().unwrap().to_string()) };
        assert_eq!(proc(p), ("execution".into(), "Préparation démarrage".into()));
        let suivi: i64 = c.query_row("SELECT id FROM pages WHERE title='Suivi'", [], |r| r.get(0)).unwrap();
        c.execute("UPDATE pages SET parent_id=?1 WHERE id=?2", [suivi, p]).unwrap();
        assert_eq!(proc(p), ("suivi".into(), String::new()));
        assert_eq!(process_of_target("Lancement"), Some(("lancement".into(), String::new())));
        assert_eq!(process_of_target("Dossier inconnu"), None);
        let t = load_template(&c);
        assert_eq!(t["layout"]["header"]["h"], 33);
    }
}

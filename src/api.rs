//! API JSON : espaces, pages, templates, images, recherche, références.
use crate::db::{Db, NEXT_PAGE_ID};
use crate::refs;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub port: u16,
    /// Fenêtres ouvertes et leur dernier signe de vie, pour l'arrêt automatique.
    pub ping: crate::update::Windows,
}

#[derive(Debug)]
pub struct AppError(pub StatusCode, pub String);
impl<E: std::fmt::Display> From<E> for AppError {
    fn from(e: E) -> Self {
        AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    }
}
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}
pub fn bad(msg: impl Into<String>) -> AppError {
    AppError(StatusCode::BAD_REQUEST, msg.into())
}
pub fn not_found() -> AppError {
    AppError(StatusCode::NOT_FOUND, "Introuvable".into())
}
pub type R<T> = Result<T, AppError>;

/// Exécute `f` dans une transaction : tout est enregistré, ou rien si une étape échoue.
pub fn atomic<T>(c: &Connection, f: impl FnOnce() -> R<T>) -> R<T> {
    if !c.is_autocommit() { return f(); } // déjà dans une transaction
    let tx = c.unchecked_transaction()?;
    let v = f()?;
    tx.commit()?;
    Ok(v)
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/spaces", get(list_spaces).post(create_space))
        .route("/api/spaces/{id}", put(update_space).delete(delete_space))
        .route("/api/spaces/{id}/tree", get(space_tree))
        .route("/api/templates", get(list_templates))
        .route("/api/pages", post(create_page))
        .route("/api/pages/{id}", get(get_page).put(update_page).delete(delete_page))
        .route("/api/pages/{id}/move", post(move_page))
        .route("/api/pages/{id}/rev", get(page_rev))
        .route("/api/pages/{id}/draft", get(get_draft).put(put_draft).delete(delete_draft))
        .route("/api/pages/{id}/revisions", get(list_revisions))
        .route("/api/revisions/{id}", get(get_revision))
        .route("/api/resolve", get(resolve_ref))
        .route("/api/lookup", get(lookup))
        .route("/api/search", get(search))
        .route("/api/images", post(upload_image))
        .route("/api/images/{id}", get(get_image))
        .route("/api/md2blocks", post(md2blocks))
}

// ---------- Espaces ----------

async fn list_spaces(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let mut st = c.prepare(
        "SELECT s.id, s.name, s.description, s.color, (SELECT COUNT(*) FROM pages p WHERE p.space_id=s.id), s.meta FROM spaces s ORDER BY position, id",
    )?;
    let rows: Vec<Value> = st
        .query_map([], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?, "color": r.get::<_, String>(3)?, "pages": r.get::<_, i64>(4)?, "meta": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).ok().filter(Value::is_object).unwrap_or(json!({}))}))
        })?
        .collect::<Result<_, _>>()?;
    Ok(Json(json!(rows)))
}

#[derive(Deserialize)]
struct SpaceIn {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    color: Option<String>,
    /// Type (documentation / projet), site, nature, destination…
    #[serde(default)]
    meta: Option<Value>,
    /// Créer l'arborescence du processus projet
    #[serde(default)]
    process_tree: bool,
}

fn clean_meta(m: &Option<Value>) -> Option<String> {
    let m = m.as_ref()?.as_object()?;
    let mut out = serde_json::Map::new();
    for k in ["type", "site", "nature", "destination", "type_doc", "valideur", "classification", "version", "root", "url"] {
        if let Some(v) = m.get(k).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()) {
            out.insert(k.into(), json!(v.chars().take(if k == "root" || k == "url" { 600 } else { 120 }).collect::<String>()));
        }
    }
    Some(Value::Object(out).to_string())
}

async fn create_space(State(s): State<AppState>, headers: HeaderMap, Json(b): Json<SpaceIn>) -> R<Json<Value>> {
    if b.name.trim().is_empty() {
        return Err(bad("Nom obligatoire"));
    }
    let c = s.db.lock().unwrap();
    let tx = c.unchecked_transaction()?;
    c.execute(
        "INSERT INTO spaces(name, description, color, position, meta) VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(position),0)+1 FROM spaces), ?4)",
        params![b.name.trim(), b.description, b.color.clone().unwrap_or_else(|| "#6366f1".into()), clean_meta(&b.meta).unwrap_or_else(|| "{}".into())],
    )?;
    let id = c.last_insert_rowid();
    if b.process_tree {
        crate::doc::create_process_tree(&c, id, &user_of(&headers))?;
    }
    tx.commit()?;
    // Projet sur OneDrive : les dossiers sont créés tout de suite dans le dossier Teams
    let disk = crate::fichiers::sync_dirs(&c, id).err();
    Ok(Json(json!({"id": id, "disk": disk})))
}

async fn update_space(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<SpaceIn>) -> R<Json<Value>> {
    if b.name.trim().is_empty() { return Err(bad("Nom obligatoire")); }
    let c = s.db.lock().unwrap();
    let old_root = crate::fichiers::space_root(&c, id);
    c.execute(
        "UPDATE spaces SET name=?1, description=?2, color=COALESCE(?3, color), meta=COALESCE(?5, meta) WHERE id=?4",
        params![b.name.trim(), b.description, b.color, id, clean_meta(&b.meta)],
    )?;
    let root = crate::fichiers::space_root(&c, id);
    let disk = if root.is_some() && root != old_root { crate::fichiers::sync_dirs(&c, id).err() } else { None };
    Ok(Json(json!({"ok": true, "disk": disk})))
}

async fn delete_space(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    backup_before_delete(&c)?;
    Ok(Json(json!({"ok": true, "trash": crate::corbeille::delete_space(&c, id, &user_of(&headers))?})))
}

/// Copie de la base avant une suppression en masse (espace, base documentée) : elle reste récupérable.
pub fn backup_before_delete(c: &Connection) -> R<()> {
    let Some(path) = c.path().filter(|p| !p.is_empty()) else { return Ok(()) };
    crate::db::backup(c, path, "avant-suppression").map(|_| ()).map_err(|e| bad(format!("Sauvegarde impossible avant suppression, rien n'a été supprimé : {e}")))
}

async fn space_tree(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    // Projet sur Teams / OneDrive : les dossiers et documents créés à la main y apparaissent directement
    let disk = crate::fichiers::read_disk(&s.db, id);
    let c = s.db.lock().unwrap();
    let layout = match disk {
        // Une intégration impossible n'empêche pas d'afficher l'arbre
        Some(d) => Some(match crate::fichiers::auto_adopt(&c, id, &d) {
            Ok((_, l)) => l,
            Err(e) => { crate::say!("Intégration des fichiers de l'espace {id} impossible : {}", e.1); crate::fichiers::Layout::load(&c, id)? }
        }),
        None => None,
    };
    // Les dossiers portent leur couleur et leur icône (content.folder)
    let mut st = c.prepare_cached(
        "SELECT id, parent_id, title, kind, code, x->>'$.folder.color', x->>'$.folder.icon', x->>'$.folder.processus', x->>'$.file.name', statut
         FROM (SELECT id, parent_id, title, kind, code, position, CASE WHEN kind='fichier' AND json_valid(doc) THEN doc->>'$.statut' END AS statut, CASE WHEN kind IN ('dossier','fichier') AND json_valid(content) THEN content END AS x
               FROM pages WHERE space_id=?1 AND is_template=0) ORDER BY position, title",
    )?;
    let rows: Vec<Value> = st
        .query_map([id], |r| {
            let (id, kind) = (r.get::<_, i64>(0)?, r.get::<_, String>(3)?);
            let mut v = json!({"id": id, "parent_id": r.get::<_, Option<i64>>(1)?, "title": r.get::<_, String>(2)?, "code": r.get::<_, String>(4)?});
            if kind == "dossier" {
                if let Some(col) = r.get::<_, Option<String>>(5)? { v["color"] = json!(col); }
                if let Some(ic) = r.get::<_, Option<String>>(6)? { v["icon"] = json!(ic); }
                if let Some(pr) = r.get::<_, Option<String>>(7)?.filter(|x| !x.is_empty()) { v["processus"] = json!(pr); }
                // Emplacement OneDrive (espaces projet)
                if let Some((disk, setting)) = layout.as_ref().and_then(|l| l.shown(id)) { v["disk"] = json!(disk); v["disk_setting"] = json!(setting); }
            } else if kind == "fichier" {
                if let Some(f) = r.get::<_, Option<String>>(8)? { v["file"] = json!(f); }
                if let Some(s) = r.get::<_, Option<String>>(9)? { v["statut"] = json!(s); }
            }
            v["kind"] = json!(kind);
            Ok(v)
        })?
        .collect::<Result<_, _>>()?;
    Ok(Json(json!(rows)))
}

// ---------- Pages ----------

async fn list_templates(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let mut st = c.prepare("SELECT id, title, kind, summary FROM pages WHERE is_template=1 ORDER BY title")?;
    let rows: Vec<Value> = st
        .query_map([], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "summary": r.get::<_, String>(3)?})))?
        .collect::<Result<_, _>>()?;
    Ok(Json(json!(rows)))
}

pub fn page_row(c: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    c.prepare_cached(
        "SELECT id, space_id, parent_id, title, kind, code, summary, content, is_template, template_id, created_at, updated_at, created_by, updated_by, module, rev FROM pages WHERE id=?1",
    )?
    .query_row([id], |r| {
            let content: String = r.get(7)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "space_id": r.get::<_, Option<i64>>(1)?, "parent_id": r.get::<_, Option<i64>>(2)?,
                "title": r.get::<_, String>(3)?, "kind": r.get::<_, String>(4)?, "code": r.get::<_, String>(5)?,
                "summary": r.get::<_, String>(6)?, "content": serde_json::from_str::<Value>(&content).unwrap_or(json!({"blocks":[]})),
                "is_template": r.get::<_, i64>(8)? == 1, "template_id": r.get::<_, Option<i64>>(9)?,
                "created_at": r.get::<_, String>(10)?, "updated_at": r.get::<_, String>(11)?,
                "created_by": r.get::<_, String>(12)?, "updated_by": r.get::<_, String>(13)?, "module": r.get::<_, String>(14)?, "rev": r.get::<_, i64>(15)?,
            }))
        })
    .optional()
}

/// Trouve la page cible d'une référence (type + code, ou id/titre pour `page`).
pub fn resolve_page(c: &Connection, kind: &str, target: &str) -> Option<(i64, String)> {
    let find = |sql: &str, p: &[&dyn rusqlite::ToSql]| c.prepare_cached(sql).and_then(|mut st| st.query_row(p, |r| Ok((r.get(0)?, r.get(1)?)))).ok();
    if kind == "page" {
        if let Ok(id) = target.parse::<i64>() {
            return find("SELECT id, title FROM pages WHERE id=?1 AND is_template=0", &[&id]);
        }
        return find("SELECT id, title FROM pages WHERE (title=?1 COLLATE NOCASE OR code=?1 COLLATE NOCASE) AND is_template=0 ORDER BY id LIMIT 1", &[&target]);
    }
    find("SELECT id, title FROM pages WHERE kind=?1 AND code=?2 COLLATE NOCASE AND is_template=0 ORDER BY id LIMIT 1", &[&kind, &target])
}

/// Trouve une table (et éventuellement une colonne) de la base documentée.
/// Référence `[[db:BASE]]` ou `[[db:BASE/Domaine]]` (domaine d'utilisation ou schéma personnalisé).
pub fn resolve_db(c: &Connection, target: &str) -> Option<Value> {
    let (name, module) = match target.split_once('/') {
        Some((n, m)) => (n.trim(), Some(m.trim())),
        None => (target.trim(), None),
    };
    let (id, dbname): (i64, String) = c.query_row("SELECT id, name FROM dbs WHERE name=?1 COLLATE NOCASE", [name], |r| Ok((r.get(0)?, r.get(1)?))).ok()?;
    let mut v = json!({"db_id": id, "db": dbname, "module": null, "custom": false});
    if let Some(m) = module.filter(|m| !m.is_empty()) {
        let found: Option<(String, i64)> = c
            .query_row("SELECT name, custom FROM db_modules WHERE db_id=?1 AND name=?2 COLLATE NOCASE", params![id, m], |r| Ok((r.get(0)?, r.get(1)?)))
            .ok()
            .or_else(|| c.query_row("SELECT module, 0 FROM db_tables WHERE db_id=?1 AND module=?2 COLLATE NOCASE LIMIT 1", params![id, m], |r| Ok((r.get(0)?, r.get(1)?))).ok());
        match found {
            Some((n, cu)) => { v["module"] = json!(n); v["custom"] = json!(cu != 0); }
            None => { v["module"] = json!(m); v["module_missing"] = json!(true); }
        }
    }
    Some(v)
}

pub fn resolve_table(c: &Connection, target: &str) -> Option<Value> {
    let (table, col) = match target.split_once('.') {
        Some((t, col)) => (t.trim(), Some(col.trim())),
        None => (target.trim(), None),
    };
    let (tid, db_id, label, descr): (i64, i64, String, String) = c
        .prepare_cached("SELECT id, db_id, label, description FROM db_tables WHERE name=?1 COLLATE NOCASE ORDER BY db_id LIMIT 1").ok()?
        .query_row(
            [table],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok()?;
    let mut v = json!({"table_id": tid, "db_id": db_id, "table": table, "label": label, "description": descr});
    if let Some(col) = col {
        if let Ok((name, ty, nullable, pk, cdesc, clabel)) = c.prepare_cached("SELECT name, data_type, nullable, pk, description, label FROM db_columns WHERE table_id=?1 AND name=?2 COLLATE NOCASE").ok()?.query_row(
            params![tid, col],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?)),
        ) {
            v["column"] = json!({"name": name, "type": ty, "nullable": nullable == 1, "pk": pk == 1, "description": cdesc, "label": clabel});
        } else {
            v["column_missing"] = json!(col);
        }
    }
    Some(v)
}

/// Résolution de toutes les références d'une page + pages qui la référencent.
pub fn enrich(c: &Connection, page: &mut Value) -> rusqlite::Result<()> {
    let id = page["id"].as_i64().unwrap_or(0);
    let refs = refs::extract(&page["content"]);
    let mut resolved = serde_json::Map::new();
    for r in &refs {
        let key = format!("{}:{}", r.kind, r.target.to_uppercase());
        if resolved.contains_key(&key) {
            continue;
        }
        let v = if r.kind == "table" {
            resolve_table(c, &r.target).map(|t| json!({"type": "table", "info": t})).unwrap_or(json!(null))
        } else if r.kind == "db" {
            resolve_db(c, &r.target).map(|t| json!({"type": "db", "info": t})).unwrap_or(json!(null))
        } else {
            resolve_page(c, &r.kind, &r.target).map(|(pid, title)| json!({"type": "page", "id": pid, "title": title})).unwrap_or(json!(null))
        };
        resolved.insert(key, v);
    }
    page["resolved"] = Value::Object(resolved);
    // Pages qui pointent vers celle-ci
    let kind = page["kind"].as_str().unwrap_or("").to_string();
    let code = page["code"].as_str().unwrap_or("").to_string();
    let title = page["title"].as_str().unwrap_or("").to_string();
    let mut st = c.prepare_cached(
        "SELECT DISTINCT p.id, p.title, p.kind, p.code, r.usage FROM page_refs r JOIN pages p ON p.id=r.page_id
         WHERE p.is_template=0 AND p.id<>?1 AND r.rowid IN (
            SELECT rowid FROM page_refs WHERE kind=?2 AND ?3<>'' AND target=?3 COLLATE NOCASE
            UNION ALL SELECT rowid FROM page_refs WHERE kind='page' AND target=CAST(?1 AS TEXT)
            UNION ALL SELECT rowid FROM page_refs WHERE kind='page' AND target=?4 COLLATE NOCASE)
         ORDER BY p.kind, p.title",
    )?;
    let back: Vec<Value> = st
        .query_map(params![id, kind, code, title], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "code": r.get::<_, String>(3)?, "usage": r.get::<_, String>(4)?}))
        })?
        .collect::<Result<_, _>>()?;
    page["backlinks"] = json!(back);
    locate(c, page)
}

/// Fil d'Ariane et module effectif d'une page.
pub fn locate(c: &Connection, page: &mut Value) -> rusqlite::Result<()> {
    let mut crumbs = vec![];
    let mut parent = page["parent_id"].as_i64();
    while let Some(pid) = parent {
        let (t, pp): (String, Option<i64>) = c.prepare_cached("SELECT title, parent_id FROM pages WHERE id=?1")?.query_row([pid], |r| Ok((r.get(0)?, r.get(1)?)))?;
        crumbs.insert(0, json!({"id": pid, "title": t}));
        parent = pp;
        if crumbs.len() > 20 {
            break;
        }
    }
    // Module effectif : celui saisi, sinon le 2e niveau de l'arborescence (ex. « Module Ventes »), sinon l'espace.
    let module = match page["module"].as_str().unwrap_or("") {
        "" => crumbs.get(1).or(crumbs.first()).and_then(|c| c["title"].as_str()).map(String::from)
            .or_else(|| page["space_id"].as_i64().and_then(|sid| c.query_row("SELECT name FROM spaces WHERE id=?1", [sid], |r| r.get::<_, String>(0)).ok()))
            .unwrap_or_default(),
        m => m.to_string(),
    };
    page["module_effectif"] = json!(module);
    page["breadcrumb"] = json!(crumbs);
    Ok(())
}

async fn get_page(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let mut p = page_row(&c, id)?.ok_or_else(not_found)?;
    enrich(&c, &mut p)?;
    // Brouillon laissé par cette personne sur la page
    p["draft_at"] = json!(c.query_row("SELECT saved_at FROM drafts WHERE page_id=?1 AND user=?2", params![id, user_of(&headers)], |r| r.get::<_, String>(0)).optional()?);
    Ok(Json(p))
}

pub fn save_refs(c: &Connection, id: i64, content: &Value) -> rusqlite::Result<()> {
    c.prepare_cached("DELETE FROM page_refs WHERE page_id=?1")?.execute([id])?;
    let mut st = c.prepare_cached("INSERT INTO page_refs(page_id, kind, target, usage) VALUES (?1, ?2, ?3, ?4)")?;
    for r in refs::extract(content) {
        st.execute(params![id, r.kind, r.target, r.usage])?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct PageIn {
    pub title: String,
    #[serde(default)]
    pub space_id: Option<i64>,
    #[serde(default)]
    pub parent_id: Option<i64>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub content: Option<Value>,
    #[serde(default)]
    pub is_template: bool,
    #[serde(default)]
    pub template_id: Option<i64>,
    #[serde(default)]
    pub module: Option<String>,
    /// Version de la page sur laquelle la modification a été faite : si elle a changé depuis, l'enregistrement est refusé.
    #[serde(default)]
    pub base_rev: Option<i64>,
    /// Utilisateur à l'origine de l'écriture (en-tête X-SilverDoc-User).
    #[serde(skip)]
    pub author: String,
}

/// Nom de l'utilisateur envoyé par l'interface (encodé en URI pour les accents).
pub fn user_of(h: &HeaderMap) -> String {
    let raw = h.get("x-silverdoc-user").and_then(|v| v.to_str().ok()).unwrap_or("");
    let b = raw.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&raw[i + 1..i + 3], 16) { out.push(v); i += 3; continue; }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).trim().chars().take(60).collect()
}

pub fn insert_page(c: &Connection, b: &PageIn) -> R<i64> {
    if b.title.trim().is_empty() {
        return Err(bad("Titre obligatoire"));
    }
    let (mut kind, mut content) = (b.kind.clone().unwrap_or_else(|| "libre".into()), b.content.clone());
    if let Some(tid) = b.template_id {
        let tpl = page_row(c, tid)?.ok_or_else(|| bad("Template introuvable"))?;
        if content.is_none() {
            content = Some(tpl["content"].clone());
        }
        if b.kind.is_none() {
            kind = tpl["kind"].as_str().unwrap_or("libre").to_string();
        }
    }
    let content = content.unwrap_or(json!({"blocks": [], "meta": {"deps": [], "tables": []}}));
    c.prepare_cached(&format!(
        "INSERT INTO pages(id, space_id, parent_id, title, kind, code, summary, content, is_template, template_id, module, created_by, updated_by, position)
         VALUES ({NEXT_PAGE_ID}, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, (SELECT COALESCE(MAX(position),0)+1 FROM pages WHERE space_id IS ?1 AND parent_id IS ?2))",
    ))?.execute(
        params![
            if b.is_template { None } else { b.space_id },
            b.parent_id,
            b.title.trim(),
            kind,
            b.code.clone().unwrap_or_default().trim(),
            b.summary.clone().unwrap_or_default(),
            content.to_string(),
            b.is_template as i64,
            b.template_id,
            b.module.clone().unwrap_or_default().trim(),
            b.author
        ],
    )?;
    let id = c.last_insert_rowid();
    save_refs(c, id, &content)?;
    Ok(id)
}

async fn create_page(State(s): State<AppState>, headers: HeaderMap, Json(mut b): Json<PageIn>) -> R<Json<Value>> {
    b.author = user_of(&headers);
    let c = s.db.lock().unwrap();
    if !b.is_template && b.space_id.is_none() {
        return Err(bad("Espace obligatoire"));
    }
    let id = atomic(&c, || insert_page(&c, &b))?;
    let kind: String = c.query_row("SELECT kind FROM pages WHERE id=?1", [id], |r| r.get(0))?;
    let disk = if kind == "dossier" { crate::fichiers::ensure_dir(&c, id).err() } else { None };
    Ok(Json(json!({"id": id, "disk": disk})))
}

pub fn write_page(c: &Connection, id: i64, b: &PageIn) -> R<()> {
    let old = page_row(c, id)?.ok_or_else(not_found)?;
    let content = b.content.clone().unwrap_or(old["content"].clone());
    if b.title.trim().is_empty() { return Err(bad("Titre obligatoire")); }
    // Révision : on garde l'ancienne version si le contenu change
    let changed = |k: &str, v: &Option<String>| v.as_ref().is_some_and(|v| old[k].as_str() != Some(v.trim()));
    if old["content"] != content || old["title"].as_str() != Some(b.title.trim()) || changed("summary", &b.summary) || changed("code", &b.code) || changed("kind", &b.kind) || changed("module", &b.module) {
        c.execute(
            "INSERT INTO page_revisions(page_id, title, content, author, version_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, old["title"].as_str().unwrap_or(""), old["content"].to_string(), old["updated_by"].as_str().unwrap_or(""), old["updated_at"].as_str().unwrap_or("")],
        )?;
    }
    c.execute(
        "UPDATE pages SET title=?1, kind=?2, code=?3, summary=?4, content=?5, module=?7, updated_by=?8, updated_at=datetime('now') WHERE id=?6",
        params![
            b.title.trim(),
            b.kind.clone().unwrap_or_else(|| old["kind"].as_str().unwrap_or("libre").into()),
            b.code.clone().unwrap_or_else(|| old["code"].as_str().unwrap_or("").into()).trim(),
            b.summary.clone().unwrap_or_else(|| old["summary"].as_str().unwrap_or("").into()),
            content.to_string(),
            id,
            b.module.clone().unwrap_or_else(|| old["module"].as_str().unwrap_or("").into()).trim(),
            b.author
        ],
    )?;
    save_refs(c, id, &content)?;
    Ok(())
}

async fn update_page(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap, Json(mut b): Json<PageIn>) -> R<Json<Value>> {
    b.author = user_of(&headers);
    let c = s.db.lock().unwrap();
    let rev = save_page(&c, id, &b)?;
    Ok(Json(json!({"ok": true, "rev": rev})))
}

/// Enregistre une page modifiée dans l'interface ; renvoie son nouveau numéro de version.
fn save_page(c: &Connection, id: i64, b: &PageIn) -> R<i64> {
    let rev = || -> R<(i64, String)> { c.query_row("SELECT rev, updated_by FROM pages WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.ok_or_else(not_found) };
    atomic(c, || {
        let (now, by) = rev()?;
        if b.base_rev.is_some_and(|r| r != now) {
            let who = if by.is_empty() { "quelqu'un d'autre".to_string() } else { by };
            return Err(AppError(StatusCode::CONFLICT, format!("Cette page a été modifiée par {who} pendant que vous la modifiiez.")));
        }
        let before = crate::fichiers::before_change(c, id);
        write_page(c, id, b)?;
        // Dossier impossible à renommer sur le disque : la page garde aussi son ancien nom
        crate::fichiers::after_change(c, id, before).map_err(bad)?;
        if b.base_rev.is_some() { c.execute("DELETE FROM drafts WHERE page_id=?1 AND user=?2", params![id, b.author])?; }
        Ok(rev()?.0)
    })
}

async fn delete_page(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    Ok(Json(json!({"ok": true, "trash": crate::corbeille::delete_page(&c, id, &user_of(&headers))?})))
}

/// Version actuelle d'une page (numéro, auteur) et autres personnes qui ont un brouillon récent dessus.
async fn page_rev(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let mut v = c.query_row("SELECT rev, updated_by, updated_at FROM pages WHERE id=?1", [id], |r| Ok(json!({"rev": r.get::<_, i64>(0)?, "updated_by": r.get::<_, String>(1)?, "updated_at": r.get::<_, String>(2)?})))
        .optional()?.ok_or_else(not_found)?;
    let others: Vec<String> = c.prepare_cached("SELECT user FROM drafts WHERE page_id=?1 AND user<>?2 AND saved_at > datetime('now','-10 minutes') ORDER BY user")?
        .query_map(params![id, user_of(&headers)], |r| r.get(0))?.collect::<Result<_, _>>()?;
    v["editing"] = json!(others);
    Ok(Json(v))
}

// ---------- Brouillons ----------

async fn get_draft(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let v = c.query_row("SELECT base_rev, data, saved_at FROM drafts WHERE page_id=?1 AND user=?2", params![id, user_of(&headers)], |r| {
        Ok(json!({"base_rev": r.get::<_, i64>(0)?, "data": serde_json::from_str::<Value>(&r.get::<_, String>(1)?).unwrap_or(Value::Null), "saved_at": r.get::<_, String>(2)?}))
    }).optional()?;
    Ok(Json(v.unwrap_or(Value::Null)))
}

#[derive(Deserialize)]
struct DraftIn { base_rev: i64, data: Value }

/// Modifications en cours d'une page, gardées à part : la page elle-même ne change qu'à l'enregistrement.
async fn put_draft(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap, Json(b): Json<DraftIn>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    if !c.prepare_cached("SELECT 1 FROM pages WHERE id=?1")?.exists([id])? { return Err(not_found()); }
    c.execute(
        "INSERT INTO drafts(page_id, user, base_rev, data) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(page_id, user) DO UPDATE SET base_rev=excluded.base_rev, data=excluded.data, saved_at=datetime('now')",
        params![id, user_of(&headers), b.base_rev, b.data.to_string()],
    )?;
    Ok(Json(json!({"ok": true})))
}

async fn delete_draft(State(s): State<AppState>, Path(id): Path<i64>, headers: HeaderMap) -> R<Json<Value>> {
    s.db.lock().unwrap().execute("DELETE FROM drafts WHERE page_id=?1 AND user=?2", params![id, user_of(&headers)])?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
struct MoveIn {
    space_id: i64,
    parent_id: Option<i64>,
    /// Index parmi les frères (0 = premier)
    position: usize,
}

async fn move_page(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<MoveIn>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    // Interdit de déplacer une page sous l'une de ses descendantes
    let mut cur = b.parent_id;
    while let Some(p) = cur {
        if p == id {
            return Err(bad("Impossible de déplacer une page sous elle-même"));
        }
        cur = c.query_row("SELECT parent_id FROM pages WHERE id=?1", [p], |r| r.get(0)).optional()?.flatten();
    }
    let tx = c.unchecked_transaction()?;
    let before = crate::fichiers::before_change(&c, id);
    let mut st = c.prepare("SELECT id FROM pages WHERE space_id=?1 AND parent_id IS ?2 AND id<>?3 AND is_template=0 ORDER BY position, title")?;
    let mut siblings: Vec<i64> = st.query_map(params![b.space_id, b.parent_id, id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    siblings.insert(b.position.min(siblings.len()), id);
    // Les sous-pages suivent leur parent dans le nouvel espace
    c.execute(
        "WITH RECURSIVE sub(id) AS (SELECT ?1 UNION ALL SELECT p.id FROM pages p JOIN sub ON p.parent_id=sub.id) UPDATE pages SET space_id=?2 WHERE id IN sub",
        params![id, b.space_id],
    )?;
    c.execute("UPDATE pages SET parent_id=?1 WHERE id=?2", params![b.parent_id, id])?;
    let mut place = c.prepare("UPDATE pages SET position=?1 WHERE id=?2 AND position<>?1")?;
    for (i, sid) in siblings.iter().enumerate() { place.execute(params![i as i64, sid])?; }
    // Fichier ouvert par quelqu'un : le déplacement est refusé en bloc
    crate::fichiers::after_change(&c, id, before).map_err(bad)?;
    tx.commit()?;
    Ok(Json(json!({"ok": true})))
}

async fn list_revisions(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let mut st = c.prepare("SELECT id, title, created_at, author, version_at FROM page_revisions WHERE page_id=?1 ORDER BY id DESC LIMIT 200")?;
    let rows: Vec<Value> = st
        .query_map([id], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "created_at": r.get::<_, String>(2)?, "author": r.get::<_, String>(3)?, "version_at": r.get::<_, String>(4)?})))?
        .collect::<Result<_, _>>()?;
    Ok(Json(json!(rows)))
}

async fn get_revision(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let v = c
        .query_row("SELECT page_id, title, content, created_at, author, version_at FROM page_revisions WHERE id=?1", [id], |r| {
            Ok(json!({"page_id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "content": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or(json!({})), "created_at": r.get::<_, String>(3)?, "author": r.get::<_, String>(4)?, "version_at": r.get::<_, String>(5)?}))
        })
        .optional()?
        .ok_or_else(not_found)?;
    Ok(Json(v))
}

// ---------- Références, recherche ----------

#[derive(Deserialize)]
struct ResolveQ {
    kind: String,
    target: String,
}

async fn resolve_ref(State(s): State<AppState>, Query(q): Query<ResolveQ>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    if q.kind == "table" {
        return Ok(Json(resolve_table(&c, &q.target).map(|t| json!({"type": "table", "info": t})).unwrap_or(json!(null))));
    }
    if q.kind == "db" {
        return Ok(Json(resolve_db(&c, &q.target).map(|t| json!({"type": "db", "info": t})).unwrap_or(json!(null))));
    }
    Ok(Json(resolve_page(&c, &q.kind, &q.target).map(|(id, title)| json!({"type": "page", "id": id, "title": title})).unwrap_or(json!(null))))
}

#[derive(Deserialize)]
struct LookupQ {
    #[serde(default)]
    q: String,
    #[serde(default)]
    kind: Option<String>,
}

/// Autocomplétion pour l'insertion de références : pages typées, tables et colonnes.
async fn lookup(State(s): State<AppState>, Query(q): Query<LookupQ>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let fq = crate::db::fold(q.q.trim());
    let mut out = vec![];
    let want = |k: &str| q.kind.as_deref().map(|w| w == k || (w == "page" && k != "table" && k != "db")).unwrap_or(true);
    if !matches!(q.kind.as_deref(), Some("table") | Some("db")) {
        let mut st = c.prepare(
            "SELECT id, title, kind, code FROM pages WHERE is_template=0 AND kind<>'dossier' AND (has(title, ?1) OR has(code, ?1)) ORDER BY substr(fold(code), 1, length(?1))=?1 DESC, substr(fold(title), 1, length(?1))=?1 DESC, title LIMIT 30",
        )?;
        for r in st.query_map([&fq], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
        })? {
            let (id, title, kind, code) = r?;
            let (rk, target) = if code.is_empty() || !refs::REF_KINDS.contains(&kind.as_str()) { ("page".to_string(), id.to_string()) } else { (kind.clone(), code.clone()) };
            if want(&rk) {
                out.push(json!({"ref_kind": rk, "target": target, "label": title, "kind": kind, "code": code}));
            }
        }
    }
    if want("db") {
        // Bases, domaines d'utilisation et schémas personnalisés
        let mut st = c.prepare(
            "SELECT d.name, NULL, 0 FROM dbs d WHERE has(d.name, ?1)
             UNION ALL SELECT d.name, m.name, m.custom FROM db_modules m JOIN dbs d ON d.id=m.db_id WHERE has(m.name, ?1) OR has(d.name, ?1)
             LIMIT 25",
        )?;
        for r in st.query_map([&fq], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?)))? {
            let (db, m, custom) = r?;
            let (target, label) = match &m {
                Some(m) => (format!("{db}/{m}"), format!("{db} › {m}")),
                None => (db.clone(), format!("{db} (schéma complet)")),
            };
            out.push(json!({"ref_kind": "db", "target": target, "label": label, "custom": custom != 0}));
        }
    }
    if want("table") {
        let mut st = c.prepare("SELECT name, label FROM db_tables WHERE has(name, ?1) OR has(label, ?1) ORDER BY substr(fold(name), 1, length(?1))=?1 DESC, name LIMIT 20")?;
        for r in st.query_map([&fq], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (name, label) = r?;
            out.push(json!({"ref_kind": "table", "target": name, "label": if label.is_empty() { name.clone() } else { format!("{name} — {label}") }}));
        }
        let (tq, cq) = match fq.split_once('.') {
            Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
            None => (String::new(), fq.clone()),
        };
        let mut st = c.prepare(
            "SELECT t.name, c.name, c.data_type, c.label FROM db_columns c JOIN db_tables t ON t.id=c.table_id WHERE (?1='' OR has(t.name, ?1)) AND (has(c.name, ?2) OR has(c.label, ?2)) ORDER BY t.name, c.position LIMIT 30",
        )?;
        for r in st.query_map(params![tq, cq], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))? {
            let (t, col, ty, label) = r?;
            out.push(json!({"ref_kind": "table", "target": format!("{t}.{col}"), "label": format!("{t}.{col} ({ty}){}", if label.is_empty() { String::new() } else { format!(" — {label}") })}));
        }
    }
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
struct SearchQ {
    q: String,
}

async fn search(State(s): State<AppState>, Query(q): Query<SearchQ>) -> R<Json<Value>> {
    const MAX: usize = 50;
    let needle = crate::db::fold(q.q.trim());
    if needle.len() < 2 {
        return Ok(Json(json!([])));
    }
    // Forme du mot dans le contenu enregistré (JSON : guillemets et barres obliques inverses protégés)
    let raw = serde_json::to_string(&needle)?;
    let raw = &raw[1..raw.len() - 1];
    let c = s.db.lock().unwrap();
    let mut out = vec![];
    // Les pages trouvées d'abord (titre en tête), leur contenu n'est lu que pour celles affichées
    let ids: Vec<i64> = c.prepare_cached(
        "SELECT id FROM (SELECT id, updated_at, has(title, ?1) OR has(code, ?1) AS t, content FROM pages WHERE is_template=0 AND kind<>'dossier')
         WHERE t OR has(content, ?2) ORDER BY t DESC, updated_at DESC, id",
    )?.query_map([needle.as_str(), raw], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut page = c.prepare_cached("SELECT p.title, p.kind, p.code, p.content, s.name FROM pages p LEFT JOIN spaces s ON s.id=p.space_id WHERE p.id=?1")?;
    for id in ids {
        if out.len() == MAX { break; }
        let (title, kind, code, content, space) = page.query_row([id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?))
        })?;
        let content = serde_json::from_str(&content).unwrap_or(json!({}));
        // Le mot n'est que dans des données techniques (id, image…) : pas un vrai résultat
        if !crate::db::contains_folded(&title, &needle) && !crate::db::contains_folded(&code, &needle) && !crate::db::contains_folded(&visible_strings(&content), &needle) {
            continue;
        }
        out.push(json!({"type": "page", "id": id, "title": title, "kind": kind, "code": code, "space": space, "snippet": snippet_of(&page_plain_text(&content), &needle)}));
    }
    let mut st = c.prepare_cached("SELECT db_id, id, name, label, description FROM db_tables WHERE has(name, ?1) OR has(label, ?1) OR has(description, ?1) ORDER BY has(name, ?1) DESC, name LIMIT 20")?;
    for r in st.query_map([&needle], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?)))? {
        let (db, id, name, label, descr) = r?;
        out.push(json!({"type": "table", "db_id": db, "id": id, "title": name, "snippet": if label.is_empty() { descr } else { label }}));
    }
    Ok(Json(json!(out)))
}

fn snippet_of(text: &str, needle: &str) -> String {
    let lower = crate::db::fold(text);
    match lower.find(needle) {
        Some(pos) => {
            let chars: Vec<char> = text.chars().collect();
            let cpos = lower[..pos].chars().count();
            let start = cpos.saturating_sub(60);
            let end = (cpos + needle.chars().count() + 80).min(chars.len());
            format!("{}{}{}", if start > 0 { "…" } else { "" }, chars[start..end].iter().collect::<String>(), if end < chars.len() { "…" } else { "" })
        }
        None => text.chars().take(140).collect(),
    }
}

/// Tous les textes d'une page (valeurs, pas les clés ni les identifiants techniques).
fn visible_strings(v: &Value) -> String {
    let mut out = String::new();
    fn walk(v: &Value, key: &str, out: &mut String) {
        match v {
            Value::String(s) if !matches!(key, "id" | "type" | "shot" | "ref" | "shape" | "icon" | "kind" | "layout") => { out.push_str(s); out.push(' '); }
            Value::Array(a) => a.iter().for_each(|x| walk(x, key, out)),
            Value::Object(o) => o.iter().for_each(|(k, x)| walk(x, k, out)),
            _ => {}
        }
    }
    walk(v, "", &mut out);
    out
}

/// Texte brut d'une page (titres, paragraphes, champs, tableaux).
pub fn page_plain_text(content: &Value) -> String {
    let mut out = String::new();
    for b in content["blocks"].as_array().into_iter().flatten() {
        for key in ["text", "name", "caption"] {
            if let Some(s) = b.get(key).and_then(Value::as_str) {
                out.push_str(&crate::md::plain(s));
                out.push(' ');
            }
        }
        for row in b["rows"].as_array().into_iter().flatten() {
            for cell in row.as_array().into_iter().flatten() {
                out.push_str(cell.as_str().unwrap_or(""));
                out.push(' ');
            }
        }
    }
    if let Some(t) = content["file"]["text"].as_str() { out.push_str(t); }
    out.replace('\n', " ")
}

// ---------- Images ----------

async fn upload_image(State(s): State<AppState>, body: Bytes) -> R<Json<Value>> {
    if body.is_empty() {
        return Err(bad("Image vide"));
    }
    // Format réel du fichier, et non celui annoncé : une image mal étiquetée casserait les exports
    let format = image::guess_format(&body).map_err(|e| bad(format!("Image illisible : {e}")))?;
    let img = tokio::task::block_in_place(|| image::load_from_memory_with_format(&body, format)).map_err(|e| bad(format!("Image illisible : {e}")))?;
    // Les formats non PNG/JPEG sont convertis en PNG
    let (mime, data) = match format {
        image::ImageFormat::Png => ("image/png", body.to_vec()),
        image::ImageFormat::Jpeg => ("image/jpeg", body.to_vec()),
        _ => {
            let mut buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut buf, image::ImageFormat::Png)?;
            ("image/png", buf.into_inner())
        }
    };
    let c = s.db.lock().unwrap();
    c.execute("INSERT INTO images(mime, data, width, height) VALUES (?1, ?2, ?3, ?4)", params![mime, data, img.width(), img.height()])?;
    Ok(Json(json!({"id": c.last_insert_rowid(), "width": img.width(), "height": img.height()})))
}

pub fn load_image(c: &Connection, id: i64) -> rusqlite::Result<Option<(String, Vec<u8>)>> {
    c.prepare_cached("SELECT mime, data FROM images WHERE id=?1")?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?))).optional()
}

async fn get_image(State(s): State<AppState>, Path(id): Path<i64>) -> R<Response> {
    let c = s.db.lock().unwrap();
    let (mime, data) = load_image(&c, id)?.ok_or_else(not_found)?;
    Ok(([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "public, max-age=31536000, immutable".into())], data).into_response())
}

#[derive(Deserialize)]
struct MdIn {
    markdown: String,
}

async fn md2blocks(Json(b): Json<MdIn>) -> R<Json<Value>> {
    let prefix = format!("m{}_", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 100000).unwrap_or(0));
    Ok(Json(json!(crate::md::to_blocks(&b.markdown, &mut crate::md::IdGen(0, prefix)))))
}

#[allow(dead_code)]
pub fn kinds_map() -> HashMap<&'static str, &'static str> {
    HashMap::from([
        ("libre", "Page"),
        ("menu", "Menu"),
        ("prog", "Programme"),
        ("ve", "Variable d'environnement"),
        ("param", "Table de paramétrage"),
        ("ecran", "Écran"),
        ("procedure", "Procédure"),
        ("dossier", "Dossier"),
    ])
}

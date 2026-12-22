//! Documentation des bases de données : import JSON, consultation, mise en page du schéma.
use crate::api::{AppState, R, atomic, backup_before_delete, bad, not_found};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{get, post, put},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/dbs", get(list_dbs))
        .route("/api/dbs/import", post(import))
        .route("/api/dbs/{id}", get(get_schema).delete(delete_db))
        .route("/api/dbs/{id}/layout", put(save_layout))
        .route("/api/dbs/{id}/module-view", put(save_module_view))
        .route("/api/dbs/{id}/custom-view", post(create_custom_view).put(rename_custom_view).delete(delete_custom_view))
        .route("/api/dbs/{id}/relations", post(add_relation))
        .route("/api/relations/{id}", put(update_relation).delete(delete_relation))
        .route("/api/tables/{id}", put(update_table))
        .route("/api/tables/{id}/usages", get(table_usages))
        .route("/api/columns/{id}", put(update_column))
}

/// Couleurs des bandeaux de tables (inspirées de l'exemple fourni).
pub const PALETTE: &[&str] = &["#e5487f", "#f07c22", "#9b51e0", "#e8b41c", "#2f9ce0", "#7cc43a", "#6366f1", "#14b8a6", "#ef4444", "#a16207"];

pub fn module_color(module: &str) -> String {
    let h = module.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    PALETTE[(h as usize) % PALETTE.len()].to_string()
}

async fn list_dbs(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let mut st = c.prepare(
        "SELECT d.id, d.name, d.description, d.engine, d.imported_at, (SELECT COUNT(*) FROM db_tables t WHERE t.db_id=d.id),
         (SELECT COUNT(*) FROM db_relations r WHERE r.db_id=d.id) FROM dbs d ORDER BY d.name",
    )?;
    let rows: Vec<Value> = st
        .query_map([], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?, "engine": r.get::<_, String>(3)?,
                      "imported_at": r.get::<_, String>(4)?, "tables": r.get::<_, i64>(5)?, "relations": r.get::<_, i64>(6)?}))
        })?
        .collect::<Result<_, _>>()?;
    Ok(Json(json!(rows)))
}

#[derive(Serialize)]
pub struct Column { id: i64, name: String, #[serde(rename = "type")] ty: String, nullable: bool, pk: bool, label: String, description: String }

#[derive(Serialize)]
pub struct Table { id: i64, name: String, schema: String, label: String, description: String, module: String, color: String, x: Option<f64>, y: Option<f64>, columns: Vec<Column> }

#[derive(Serialize)]
pub struct Schema { db: Value, tables: Vec<Table>, relations: Vec<Value>, modules: Vec<Value> }

pub fn load_schema(c: &Connection, id: i64) -> R<Schema> {
    let db = c
        .query_row("SELECT id, name, description, engine, imported_at FROM dbs WHERE id=?1", [id], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?, "engine": r.get::<_, String>(3)?, "imported_at": r.get::<_, String>(4)?}))
        })
        .optional()?
        .ok_or_else(not_found)?;
    let mut st = c.prepare_cached("SELECT id, name, schema_name, label, description, module, color, x, y FROM db_tables WHERE db_id=?1 ORDER BY name")?;
    let mut tables: Vec<Table> = st
        .query_map([id], |r| {
            Ok(Table { id: r.get(0)?, name: r.get(1)?, schema: r.get(2)?, label: r.get(3)?, description: r.get(4)?, module: r.get(5)?, color: r.get(6)?, x: r.get(7)?, y: r.get(8)?, columns: vec![] })
        })?
        .collect::<Result<_, _>>()?;
    // Toutes les colonnes en une requête, rangées ensuite dans leur table
    let place: HashMap<i64, usize> = tables.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
    let mut st = c.prepare_cached("SELECT table_id, id, name, data_type, nullable, pk, label, description FROM db_columns WHERE table_id IN (SELECT id FROM db_tables WHERE db_id=?1) ORDER BY table_id, position, id")?;
    let mut rows = st.query([id])?;
    while let Some(r) = rows.next()? {
        let col = Column { id: r.get(1)?, name: r.get(2)?, ty: r.get(3)?, nullable: r.get(4)?, pk: r.get(5)?, label: r.get(6)?, description: r.get(7)? };
        if let Some(&i) = place.get(&r.get(0)?) { tables[i].columns.push(col); }
    }
    let mut st = c.prepare("SELECT id, name, from_table, from_columns, to_table, to_columns, kind, cardinality, description FROM db_relations WHERE db_id=?1 ORDER BY id")?;
    let rels: Vec<Value> = st
        .query_map([id], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "from_table": r.get::<_, String>(2)?,
                      "from_columns": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or(json!([])),
                      "to_table": r.get::<_, String>(4)?, "to_columns": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or(json!([])),
                      "kind": r.get::<_, String>(6)?, "cardinality": r.get::<_, String>(7)?, "description": r.get::<_, String>(8)?}))
        })?
        .collect::<Result<_, _>>()?;
    // Modules dans l'ordre de l'import, puis ceux qui n'existent que sur les tables
    let mut st = c.prepare("SELECT name, color, description, view, custom FROM db_modules WHERE db_id=?1 ORDER BY custom, position, name")?;
    let mut modules: Vec<Value> = st
        .query_map([id], |r| {
            let view: String = r.get(3)?;
            Ok(json!({"name": r.get::<_, String>(0)?, "color": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?,
                      "view": serde_json::from_str::<Value>(&view).unwrap_or(Value::Null), "custom": r.get::<_, i64>(4)? == 1}))
        })?
        .collect::<Result<_, _>>()?;
    let mut extra: Vec<(String, String)> = vec![];
    for t in &tables {
        let (m, col) = (t.module.as_str(), t.color.as_str());
        if !m.is_empty() && !modules.iter().any(|x| x["name"] == m) && !extra.iter().any(|x| x.0 == m) {
            extra.push((m.to_string(), col.to_string()));
        }
    }
    extra.sort();
    modules.extend(extra.into_iter().map(|(n, col)| json!({"name": n, "color": col, "description": "", "view": null})));
    Ok(Schema { db, tables, relations: rels, modules })
}

async fn get_schema(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Schema>> {
    let schema = load_schema(&s.db.lock().unwrap(), id)?;
    Ok(Json(schema)) // mis en JSON une fois la base libérée
}

async fn delete_db(State(s): State<AppState>, Path(id): Path<i64>, headers: axum::http::HeaderMap) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    backup_before_delete(&c)?;
    Ok(Json(json!({"ok": true, "trash": crate::corbeille::delete_db(&c, id, &crate::api::user_of(&headers))?})))
}

// ---------- Import ----------

fn s<'a>(v: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter().find_map(|k| v.get(*k).and_then(Value::as_str)).unwrap_or("").trim()
}
fn b(v: &Value, keys: &[&str], default: bool) -> bool {
    keys.iter()
        .find_map(|k| v.get(*k).map(|x| x.as_bool().unwrap_or_else(|| matches!(x.as_str(), Some("1" | "true" | "oui" | "yes" | "YES")) || x.as_i64() == Some(1))))
        .unwrap_or(default)
}
fn str_list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect(),
        Some(Value::String(s)) => s.split(',').map(|x| x.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
}

#[derive(Deserialize)]
struct ImportQ {
    #[serde(default)]
    mode: Option<String>,
}

/// Importe (ou met à jour) un schéma au format `silverdoc-schema/1`.
/// Mode `merge` (défaut) : les descriptions, couleurs et positions déjà saisies sont conservées.
/// Mode `replace` : la base est entièrement remplacée.
pub fn import_schema(c: &Connection, data: &Value, replace: bool) -> R<Value> {
    let dbv = data.get("database").ok_or_else(|| bad("Clé \"database\" manquante"))?;
    let name = s(dbv, &["name"]);
    if name.is_empty() {
        return Err(bad("database.name est obligatoire"));
    }
    let tables = data.get("tables").and_then(Value::as_array).ok_or_else(|| bad("Clé \"tables\" manquante ou invalide"))?;
    let mut warnings: Vec<String> = vec![];
    atomic(c, || {
        let existing: Option<i64> = c.query_row("SELECT id FROM dbs WHERE name=?1", [name], |r| r.get(0)).optional()?;
        if let (Some(id), true) = (existing, replace) {
            c.execute("DELETE FROM dbs WHERE id=?1", [id])?;
        }
        let db_id = match existing.filter(|_| !replace) {
            Some(id) => {
                c.execute(
                    "UPDATE dbs SET description=CASE WHEN ?1<>'' THEN ?1 ELSE description END, engine=CASE WHEN ?2<>'' THEN ?2 ELSE engine END, imported_at=datetime('now') WHERE id=?3",
                    params![s(dbv, &["description"]), s(dbv, &["engine"]), id],
                )?;
                id
            }
            None => {
                c.execute("INSERT INTO dbs(name, description, engine) VALUES (?1, ?2, ?3)", params![name, s(dbv, &["description"]), s(dbv, &["engine"])])?;
                c.last_insert_rowid()
            }
        };
        // Commentaires et cardinalités saisis dans SilverDoc sur les relations : gardés après le réimport
        let mut typed: HashMap<(String, String, String), (String, String)> = HashMap::new();
        for r in c.prepare("SELECT from_table, from_columns, to_table, cardinality, description FROM db_relations WHERE db_id=?1 AND (description<>'' OR cardinality<>'n-1')")?
            .query_map([db_id], |r| Ok(((r.get::<_, String>(0)?.to_uppercase(), r.get(1)?, r.get::<_, String>(2)?.to_uppercase()), (r.get(3)?, r.get(4)?))))? {
            let (k, v) = r?;
            typed.insert(k, v);
        }
        let mut add_rel = c.prepare("INSERT INTO db_relations(db_id, name, from_table, from_columns, to_table, to_columns, kind, cardinality, description) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
        let mut relation = |v: &Value, kind: &str, from: &str, from_cols: &[String], to: &str, to_cols: &[String]| -> rusqlite::Result<usize> {
            let from_cols = json!(from_cols).to_string();
            let (card, descr) = typed.get(&(from.to_uppercase(), from_cols.clone(), to.to_uppercase())).map(|(a, b)| (a.as_str(), b.as_str())).unwrap_or_default();
            let card = [card, s(v, &["cardinality"])].into_iter().find(|x| !x.is_empty() && *x != "n-1").unwrap_or("n-1");
            let descr = if descr.is_empty() { s(v, &["description"]) } else { descr };
            add_rel.execute(params![db_id, s(v, &["name"]), from, from_cols, to, json!(to_cols).to_string(), kind, card, descr])
        };
        let mut module_colors = std::collections::HashMap::new();
        // Ordre des modules : celui du tableau "modules" (menu de l'outil de modélisation)
        for (i, m) in data.get("modules").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let mname = s(m, &["name"]);
            if mname.is_empty() {
                continue;
            }
            if !s(m, &["color"]).is_empty() {
                module_colors.insert(mname.to_string(), s(m, &["color"]).to_string());
            }
            c.execute(
                "INSERT INTO db_modules(db_id, name, color, description, position) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(db_id, name) DO UPDATE SET color=excluded.color, position=excluded.position,
                   description=CASE WHEN description='' THEN excluded.description ELSE description END",
                params![db_id, mname, s(m, &["color"]), s(m, &["description"]), i as i64 + 1],
            )?;
        }
        // Tables présentes dans plusieurs modules : ajoutées à la vue des modules secondaires
        let mut also: Vec<(String, String)> = vec![];
        let (mut n_tables, mut n_cols, mut n_rels) = (0, 0, 0);
        let mut seen_tables = std::collections::HashSet::new();
        for t in tables {
            let tname = s(t, &["name", "table_name"]);
            if tname.is_empty() {
                warnings.push("Une table sans nom a été ignorée".into());
                continue;
            }
            if !seen_tables.insert(tname.to_uppercase()) {
                warnings.push(format!("Table {tname} en double : seule la première est prise"));
                continue;
            }
            let module = s(t, &["module", "group"]);
            for m in str_list(t.get("also_in")) {
                if !m.is_empty() && m != module {
                    also.push((m, tname.to_uppercase()));
                }
            }
            let color = if !s(t, &["color"]).is_empty() {
                s(t, &["color"]).to_string()
            } else if let Some(col) = module_colors.get(module) {
                col.clone()
            } else if !module.is_empty() {
                module_color(module)
            } else {
                String::new()
            };
            c.prepare_cached(
                "INSERT INTO db_tables(db_id, name, schema_name, label, description, module, color) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(db_id, name) DO UPDATE SET schema_name=excluded.schema_name,
                   label=CASE WHEN label='' THEN excluded.label ELSE label END,
                   description=CASE WHEN description='' THEN excluded.description ELSE description END,
                   module=CASE WHEN excluded.module<>'' THEN excluded.module ELSE module END,
                   color=CASE WHEN color='' THEN excluded.color ELSE color END",
            )?.execute(
                params![db_id, tname, s(t, &["schema"]), s(t, &["label"]), s(t, &["description"]), module, color],
            )?;
            let tid: i64 = c.prepare_cached("SELECT id FROM db_tables WHERE db_id=?1 AND name=?2")?.query_row(params![db_id, tname], |r| r.get(0))?;
            n_tables += 1;
            let pk_list: Vec<String> = str_list(t.get("primary_key")).iter().map(|x| x.to_uppercase()).collect();
            let mut keep = vec![];
            for (pos, col) in t.get("columns").and_then(Value::as_array).into_iter().flatten().enumerate() {
                let cname = s(col, &["name", "column_name"]);
                if cname.is_empty() {
                    continue;
                }
                let pk = b(col, &["pk", "primary_key", "is_pk"], false) || pk_list.contains(&cname.to_uppercase());
                c.prepare_cached(
                    "INSERT INTO db_columns(table_id, name, data_type, nullable, pk, label, description, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(table_id, name) DO UPDATE SET data_type=excluded.data_type, nullable=excluded.nullable, pk=excluded.pk, position=excluded.position,
                       label=CASE WHEN label='' THEN excluded.label ELSE label END,
                       description=CASE WHEN description='' THEN excluded.description ELSE description END",
                )?.execute(
                    params![tid, cname, s(col, &["type", "data_type"]), b(col, &["nullable", "is_nullable"], true) as i64, pk as i64, s(col, &["label"]), s(col, &["description"]), pos as i64],
                )?;
                keep.push(cname.to_string());
                n_cols += 1;
            }
            // Colonnes disparues de la base : supprimées
            let mut st = c.prepare_cached("SELECT id, name FROM db_columns WHERE table_id=?1")?;
            let existing_cols: Vec<(i64, String)> = st.query_map([tid], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            for (cid, cname) in existing_cols {
                if !keep.iter().any(|k| k == &cname) {
                    c.execute("DELETE FROM db_columns WHERE id=?1", [cid])?;
                }
            }
            // Clés étrangères déclarées : remplacées à chaque import
            c.prepare_cached("DELETE FROM db_relations WHERE db_id=?1 AND from_table=?2 AND kind='fk'")?.execute(params![db_id, tname])?;
            for fk in t.get("foreign_keys").and_then(Value::as_array).into_iter().flatten() {
                let refs = fk.get("references");
                let to_table = refs.map(|r| s(r, &["table"])).filter(|x| !x.is_empty()).unwrap_or_else(|| s(fk, &["ref_table", "to_table", "references_table"]));
                let from_cols = str_list(fk.get("columns").or(fk.get("from_columns")));
                let to_cols = str_list(refs.and_then(|r| r.get("columns")).or(fk.get("ref_columns")).or(fk.get("to_columns")));
                if to_table.is_empty() || from_cols.is_empty() {
                    warnings.push(format!("Clé étrangère incomplète ignorée sur {tname}"));
                    continue;
                }
                relation(fk, "fk", tname, &from_cols, to_table, &to_cols)?;
                n_rels += 1;
            }
        }
        // Relations logiques (non déclarées en base mais utilisées pour les jointures)
        for r in data.get("relations").and_then(Value::as_array).into_iter().flatten() {
            let (ft, tt) = (s(r, &["from_table"]), s(r, &["to_table"]));
            let (fc, tc) = (str_list(r.get("from_columns")), str_list(r.get("to_columns")));
            if ft.is_empty() || tt.is_empty() || fc.is_empty() {
                warnings.push("Relation logique incomplète ignorée".into());
                continue;
            }
            c.prepare_cached("DELETE FROM db_relations WHERE db_id=?1 AND kind='logique' AND from_table=?2 AND to_table=?3 AND from_columns=?4")?.execute(
                params![db_id, ft, tt, json!(fc).to_string()],
            )?;
            relation(r, "logique", ft, &fc, tt, &tc)?;
            n_rels += 1;
        }
        for (m, tname) in also {
            let view: Option<String> = c.query_row("SELECT view FROM db_modules WHERE db_id=?1 AND name=?2", params![db_id, m], |r| r.get(0)).optional()?;
            let mut v: Value = view.as_deref().and_then(|x| serde_json::from_str(x).ok()).unwrap_or(json!({}));
            if !v.is_object() {
                v = json!({});
            }
            let pins = v.as_object_mut().unwrap().entry("pins").or_insert(json!([]));
            if let Some(a) = pins.as_array_mut() {
                if !a.iter().any(|x| x.as_str() == Some(tname.as_str())) {
                    a.push(json!(tname));
                }
            }
            c.execute(
                "INSERT INTO db_modules(db_id, name, position, view) VALUES (?1, ?2, 100000, ?3) ON CONFLICT(db_id, name) DO UPDATE SET view=excluded.view",
                params![db_id, m, v.to_string()],
            )?;
        }
        // Vérifie que les tables cibles existent
        let mut st = c.prepare("SELECT DISTINCT r.to_table FROM db_relations r WHERE r.db_id=?1 AND NOT EXISTS (SELECT 1 FROM db_tables t WHERE t.db_id=r.db_id AND t.name=r.to_table COLLATE NOCASE)")?;
        for missing in st.query_map([db_id], |r| r.get::<_, String>(0))? {
            warnings.push(format!("Table référencée absente de l'import : {}", missing?));
        }
        Ok(json!({"db_id": db_id, "tables": n_tables, "columns": n_cols, "relations": n_rels, "warnings": warnings}))
    })
}

async fn import(State(st): State<AppState>, Query(q): Query<ImportQ>, body: String) -> R<Json<Value>> {
    let data: Value = serde_json::from_str(body.trim_start_matches('\u{feff}')).map_err(|e| bad(format!("JSON invalide : {e}")))?;
    let c = st.db.lock().unwrap();
    let replace = q.mode.as_deref() == Some("replace");
    if replace { backup_before_delete(&c)?; }
    Ok(Json(import_schema(&c, &data, replace)?))
}

// ---------- Édition ----------

#[derive(Deserialize)]
struct LayoutIn {
    positions: Vec<(i64, f64, f64)>,
}

async fn save_layout(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<LayoutIn>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    atomic(&c, || {
        let mut st = c.prepare("UPDATE db_tables SET x=?1, y=?2 WHERE id=?3 AND db_id=?4")?;
        for (tid, x, y) in b.positions { st.execute(params![x, y, tid, id])?; }
        Ok(())
    })?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
struct ModuleViewIn {
    module: String,
    view: Value,
}

#[derive(Deserialize)]
struct CustomIn {
    name: String,
    #[serde(default)]
    to: String,
}

/// Schéma personnalisé : l'utilisateur choisit ses tables, SilverDoc ajoute les tables de liaison.
async fn create_custom_view(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<CustomIn>) -> R<Json<Value>> {
    let name = b.name.trim();
    if name.is_empty() {
        return Err(bad("Nom obligatoire"));
    }
    let c = s.db.lock().unwrap();
    let taken: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM db_modules WHERE db_id=?1 AND name=?2) OR EXISTS(SELECT 1 FROM db_tables WHERE db_id=?1 AND module=?2)", params![id, name], |r| r.get(0))?;
    if taken {
        return Err(bad("Ce nom est déjà utilisé par un schéma ou un domaine"));
    }
    c.execute("INSERT INTO db_modules(db_id, name, position, view, custom) VALUES (?1, ?2, 0, '{}', 1)", params![id, name])?;
    Ok(Json(json!({"ok": true})))
}

async fn rename_custom_view(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<CustomIn>) -> R<Json<Value>> {
    let to = b.to.trim();
    if to.is_empty() {
        return Err(bad("Nom obligatoire"));
    }
    let c = s.db.lock().unwrap();
    let taken: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM db_modules WHERE db_id=?1 AND name=?2) OR EXISTS(SELECT 1 FROM db_tables WHERE db_id=?1 AND module=?2)", params![id, to], |r| r.get(0))?;
    if taken {
        return Err(bad("Ce nom est déjà utilisé par un schéma ou un domaine"));
    }
    c.execute("UPDATE db_modules SET name=?3 WHERE db_id=?1 AND name=?2 AND custom=1", params![id, b.name, to])?;
    Ok(Json(json!({"ok": true})))
}

async fn delete_custom_view(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<CustomIn>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    c.execute("DELETE FROM db_modules WHERE db_id=?1 AND name=?2 AND custom=1", params![id, b.name])?;
    Ok(Json(json!({"ok": true})))
}

/// Vue d'un module : tables ajoutées depuis d'autres modules et positions des cartes.
async fn save_module_view(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<ModuleViewIn>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    c.execute(
        "INSERT INTO db_modules(db_id, name, position, view) VALUES (?1, ?2, 100000, ?3) ON CONFLICT(db_id, name) DO UPDATE SET view=excluded.view",
        params![id, b.module, b.view.to_string()],
    )?;
    Ok(Json(json!({"ok": true})))
}

async fn update_table(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<Value>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    for key in ["label", "description", "module", "color"] {
        if let Some(v) = b.get(key).and_then(Value::as_str) {
            c.execute(&format!("UPDATE db_tables SET {key}=?1 WHERE id=?2"), params![v, id])?;
        }
    }
    Ok(Json(json!({"ok": true})))
}

async fn update_column(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<Value>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    for key in ["label", "description"] {
        if let Some(v) = b.get(key).and_then(Value::as_str) {
            c.execute(&format!("UPDATE db_columns SET {key}=?1 WHERE id=?2"), params![v, id])?;
        }
    }
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
struct RelIn {
    from_table: String,
    from_columns: Vec<String>,
    to_table: String,
    to_columns: Vec<String>,
    #[serde(default)]
    cardinality: Option<String>,
    #[serde(default)]
    description: String,
}

async fn add_relation(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<RelIn>) -> R<Json<Value>> {
    if b.from_table.is_empty() || b.to_table.is_empty() || b.from_columns.is_empty() || b.from_columns.len() != b.to_columns.len() {
        return Err(bad("Relation incomplète : il faut autant de colonnes de chaque côté"));
    }
    let c = s.db.lock().unwrap();
    c.execute(
        "INSERT INTO db_relations(db_id, from_table, from_columns, to_table, to_columns, kind, cardinality, description) VALUES (?1, ?2, ?3, ?4, ?5, 'logique', ?6, ?7)",
        params![id, b.from_table, json!(b.from_columns).to_string(), b.to_table, json!(b.to_columns).to_string(), b.cardinality.unwrap_or_else(|| "n-1".into()), b.description],
    )?;
    Ok(Json(json!({"id": c.last_insert_rowid()})))
}

async fn update_relation(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<Value>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    for key in ["description", "cardinality"] {
        if let Some(v) = b.get(key).and_then(Value::as_str) {
            c.execute(&format!("UPDATE db_relations SET {key}=?1 WHERE id=?2"), params![v, id])?;
        }
    }
    Ok(Json(json!({"ok": true})))
}

async fn delete_relation(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    c.execute("DELETE FROM db_relations WHERE id=?1", [id])?;
    Ok(Json(json!({"ok": true})))
}

/// Pages (programmes, menus…) qui utilisent une table ou une de ses colonnes.
async fn table_usages(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let name: String = c.query_row("SELECT name FROM db_tables WHERE id=?1", [id], |r| r.get(0)).optional()?.ok_or_else(not_found)?;
    let mut st = c.prepare(
        "SELECT p.id, p.title, p.kind, p.code, group_concat(DISTINCT CASE WHEN r.usage<>'' THEN r.usage END), group_concat(DISTINCT CASE WHEN instr(r.target,'.')>0 THEN substr(r.target, instr(r.target,'.')+1) END)
         FROM page_refs r JOIN pages p ON p.id=r.page_id
         WHERE p.is_template=0 AND r.kind='table' AND (r.target=?1 COLLATE NOCASE OR substr(r.target, 1, length(?1)+1)=?1 || '.' COLLATE NOCASE)
         GROUP BY p.id ORDER BY p.kind, p.title",
    )?;
    let rows: Vec<Value> = st
        .query_map([&name], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "code": r.get::<_, String>(3)?,
                      "usage": r.get::<_, Option<String>>(4)?.unwrap_or_default(), "columns": r.get::<_, Option<String>>(5)?.unwrap_or_default()}))
        })?
        .collect::<Result<_, _>>()?;
    Ok(Json(json!(rows)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_merge_keeps_descriptions() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        let data: Value = serde_json::from_str(include_str!("../docs/exemple-schema.json")).unwrap();
        let r = import_schema(&c, &data, false).unwrap();
        assert!(r["tables"].as_i64().unwrap() >= 5, "{r}");
        assert!(r["warnings"].as_array().unwrap().is_empty(), "{r}");
        c.execute("UPDATE db_tables SET description='ma description' WHERE name='CLIENT'", []).unwrap();
        import_schema(&c, &data, false).unwrap();
        let d: String = c.query_row("SELECT description FROM db_tables WHERE name='CLIENT'", [], |r| r.get(0)).unwrap();
        assert_eq!(d, "ma description");
        let n: i64 = c.query_row("SELECT COUNT(*) FROM db_relations WHERE kind='fk'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, r["relations"].as_i64().unwrap() - 1);
    }

    #[test]
    fn reimport_keeps_relation_descriptions() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        let data: Value = serde_json::from_str(include_str!("../docs/exemple-schema.json")).unwrap();
        import_schema(&c, &data, false).unwrap();
        let id: i64 = c.query_row("SELECT id FROM db_relations WHERE kind='fk' ORDER BY id LIMIT 1", [], |r| r.get(0)).unwrap();
        c.execute("UPDATE db_relations SET description='saisie à la main' WHERE id=?1", [id]).unwrap();
        import_schema(&c, &data, false).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM db_relations WHERE description='saisie à la main'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn modules_keep_import_order_and_secondary_tables() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        let data = json!({"database": {"name": "M"}, "modules": [{"name": "Zeta", "color": "#111111"}, {"name": "Alpha"}],
            "tables": [{"name": "A", "module": "Alpha", "columns": [{"name": "ID"}]},
                       {"name": "Z", "module": "Zeta", "also_in": ["Alpha"], "columns": [{"name": "ID"}]},
                       {"name": "B", "module": "Beta", "columns": [{"name": "ID"}]}]});
        let r = import_schema(&c, &data, false).unwrap();
        let s = serde_json::to_value(load_schema(&c, r["db_id"].as_i64().unwrap()).unwrap()).unwrap();
        let names: Vec<&str> = s["modules"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Zeta", "Alpha", "Beta"]);
        assert_eq!(s["modules"][1]["view"]["pins"], json!(["Z"]));
        assert_eq!(s["tables"].as_array().unwrap().iter().find(|t| t["name"] == "Z").unwrap()["color"], "#111111");
    }
}

//! Corbeille : ce qui est supprimé dans SilverDoc (page, dossier, espace, base documentée) y reste
//! 30 jours et peut être restauré tel quel, historique compris.
//!
//! Les lignes supprimées sont recopiées dans `trash.payload` : le reste de l'application ne voit
//! que ce qui existe vraiment. Une page garde son identifiant, donc les liens qui y mènent remarchent.
use crate::api::{AppState, R, atomic, bad, not_found, user_of};
use axum::{Json, Router, extract::{Path, State}, http::HeaderMap, routing::{delete, get, post}};
use rusqlite::{Connection, OptionalExtension, ToSql, params, types::{Value as Sql, ValueRef}};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// Durée de conservation, en jours.
pub const DAYS: i64 = 30;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/trash", get(list).delete(empty))
        .route("/api/trash/{id}", delete(remove))
        .route("/api/trash/{id}/restore", post(restore_route))
}

const SUBTREE: &str = "WITH RECURSIVE sub(id) AS (SELECT ?1 UNION ALL SELECT p.id FROM pages p JOIN sub ON p.parent_id=sub.id)";

/// Lignes complètes d'une requête, colonne par colonne (les colonnes ajoutées plus tard suivent toutes seules).
fn dump(c: &Connection, sql: &str, id: i64) -> rusqlite::Result<Vec<Value>> {
    let mut st = c.prepare(sql)?;
    let cols: Vec<String> = st.column_names().into_iter().map(String::from).collect();
    st.query_map([id], |r| {
        let mut o = Map::new();
        for (i, col) in cols.iter().enumerate() {
            o.insert(col.clone(), match r.get_ref(i)? {
                ValueRef::Integer(n) => json!(n),
                ValueRef::Real(x) => json!(x),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                _ => Value::Null,
            });
        }
        Ok(Value::Object(o))
    })?.collect()
}

/// Réinsère une ligne ; les colonnes qui n'existent plus sont laissées de côté.
fn put_back(c: &Connection, table: &str, row: &Value, known: &HashSet<String>) -> rusqlite::Result<()> {
    let Some(o) = row.as_object() else { return Ok(()) };
    let cells: Vec<(&String, Sql)> = o.iter().filter(|(k, _)| known.contains(*k)).map(|(k, v)| (k, match v {
        Value::String(s) => Sql::Text(s.clone()),
        Value::Number(n) => n.as_i64().map(Sql::Integer).unwrap_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0))),
        _ => Sql::Null,
    })).collect();
    let cols: Vec<String> = cells.iter().map(|(k, _)| format!("\"{k}\"")).collect();
    let marks: Vec<String> = (1..=cells.len()).map(|i| format!("?{i}")).collect();
    let vals: Vec<&dyn ToSql> = cells.iter().map(|(_, v)| v as &dyn ToSql).collect();
    c.prepare_cached(&format!("INSERT INTO {table}({}) VALUES ({})", cols.join(","), marks.join(",")))?.execute(&vals[..])?;
    Ok(())
}

fn columns(c: &Connection, table: &str) -> rusqlite::Result<HashSet<String>> {
    c.prepare("SELECT name FROM pragma_table_info(?1)")?.query_map([table], |r| r.get(0))?.collect()
}

/// Réinsère des lignes en gardant leur identifiant s'il est libre. Renvoie la correspondance ancien → nouveau.
fn put_back_all(c: &Connection, table: &str, rows: &mut [Value], links: &[(&str, &HashMap<i64, i64>)]) -> rusqlite::Result<HashMap<i64, i64>> {
    let known = columns(c, table)?;
    let taken = format!("SELECT 1 FROM {table} WHERE id=?1");
    let mut ids = HashMap::new();
    for row in rows.iter_mut() {
        for (col, map) in links {
            if let Some(new) = row[*col].as_i64().and_then(|x| map.get(&x)) { row[*col] = json!(new); }
        }
        let old = row["id"].as_i64();
        if let Some(id) = old {
            if c.prepare_cached(&taken)?.exists([id])? { if let Some(o) = row.as_object_mut() { o.remove("id"); } }
        }
        put_back(c, table, row, &known)?;
        if let Some(old) = old { ids.insert(old, c.last_insert_rowid()); }
    }
    Ok(ids)
}

fn store(c: &Connection, kind: &str, title: &str, space: Option<i64>, pages: usize, author: &str, payload: &Value) -> R<i64> {
    c.execute(
        "INSERT INTO trash(kind, title, space_id, space_name, pages, deleted_by, payload) VALUES (?1, ?2, ?3, COALESCE((SELECT name FROM spaces WHERE id=?3),''), ?4, ?5, ?6)",
        params![kind, title, space, pages as i64, author, payload.to_string()],
    )?;
    Ok(c.last_insert_rowid())
}

/// Emplacement sur le disque de chaque dossier ou document (projets OneDrive).
fn places(c: &Connection, pages: &[Value]) -> Map<String, Value> {
    pages.iter().filter(|p| p["kind"] == "dossier" || p["kind"] == "fichier").filter_map(|p| {
        let id = p["id"].as_i64()?;
        Some((id.to_string(), json!(crate::fichiers::place(c, id)?.to_string_lossy())))
    }).collect()
}

/// Met une page à la corbeille, avec ses sous-pages. Un dossier ne supprime jamais ce qui est rangé
/// dedans : ses éléments remontent d'un niveau (et y retournent si le dossier est restauré).
pub fn delete_page(c: &Connection, id: i64, author: &str) -> R<i64> {
    atomic(c, || {
        let (kind, title, parent, space): (String, String, Option<i64>, Option<i64>) = c
            .query_row("SELECT kind, title, parent_id, space_id FROM pages WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?.ok_or_else(not_found)?;
        let folder = kind == "dossier";
        let pages = if folder { dump(c, "SELECT * FROM pages WHERE id=?1", id)? } else {
            dump(c, &format!("{SUBTREE} SELECT p.* FROM sub JOIN pages p ON p.id=sub.id"), id)?
        };
        let revisions = if folder { dump(c, "SELECT * FROM page_revisions WHERE page_id=?1", id)? } else {
            dump(c, &format!("{SUBTREE} SELECT r.* FROM page_revisions r WHERE r.page_id IN sub ORDER BY r.id"), id)?
        };
        let children = if folder { dump(c, "SELECT id, position FROM pages WHERE parent_id=?1 ORDER BY position", id)? } else { vec![] };
        let payload = json!({"pages": pages, "revisions": revisions, "children": children, "places": places(c, &pages)});
        let t = store(c, &kind, &title, space, pages.len(), author, &payload)?;

        crate::fichiers::before_delete(c, id).map_err(bad)?;
        crate::db::keep_page_ids(c)?;
        if folder {
            let base: i64 = c.query_row("SELECT COALESCE(MAX(position),0) FROM pages WHERE space_id IS ?1 AND parent_id IS ?2", params![space, parent], |r| r.get(0))?;
            c.execute("UPDATE pages SET parent_id=?1, position=?3+position WHERE parent_id=?2", params![parent, id, base])?;
        }
        c.execute("DELETE FROM pages WHERE id=?1", [id])?;
        Ok(t)
    })
}

/// Met un espace entier à la corbeille.
pub fn delete_space(c: &Connection, id: i64, author: &str) -> R<i64> {
    atomic(c, || {
        let space = dump(c, "SELECT * FROM spaces WHERE id=?1", id)?.pop().ok_or_else(not_found)?;
        let pages = dump(c, "SELECT * FROM pages WHERE space_id=?1 ORDER BY id", id)?;
        let revisions = dump(c, "SELECT r.* FROM page_revisions r JOIN pages p ON p.id=r.page_id WHERE p.space_id=?1 ORDER BY r.id", id)?;
        let key = format!("ignore_{id}");
        let ignored: Option<String> = c.query_row("SELECT value FROM settings WHERE key=?1", [&key], |r| r.get(0)).optional()?;
        let title = space["name"].as_str().unwrap_or("").to_string();
        let t = store(c, "espace", &title, None, pages.len(), author, &json!({"space": space, "pages": pages, "revisions": revisions, "ignored": ignored}))?;
        crate::db::keep_page_ids(c)?;
        c.execute("DELETE FROM spaces WHERE id=?1", [id])?;
        // Un futur espace peut recevoir le même identifiant : il ne doit pas hériter des éléments écartés
        c.execute("DELETE FROM settings WHERE key IN (?1, ?2)", [key, crate::graph::link_key(id)])?;
        Ok(t)
    })
}

/// Met une base de données documentée à la corbeille.
pub fn delete_db(c: &Connection, id: i64, author: &str) -> R<i64> {
    atomic(c, || {
        let db = dump(c, "SELECT * FROM dbs WHERE id=?1", id)?.pop().ok_or_else(not_found)?;
        let title = db["name"].as_str().unwrap_or("").to_string();
        let tables = dump(c, "SELECT * FROM db_tables WHERE db_id=?1", id)?;
        let payload = json!({
            "db": db, "tables": tables,
            "columns": dump(c, "SELECT x.* FROM db_columns x JOIN db_tables t ON t.id=x.table_id WHERE t.db_id=?1", id)?,
            "relations": dump(c, "SELECT * FROM db_relations WHERE db_id=?1", id)?,
            "modules": dump(c, "SELECT * FROM db_modules WHERE db_id=?1", id)?,
        });
        let t = store(c, "base", &title, None, tables.len(), author, &payload)?;
        c.execute("DELETE FROM dbs WHERE id=?1", [id])?;
        Ok(t)
    })
}

/// Efface ce qui est dans la corbeille depuis plus de 30 jours.
pub fn purge(c: &Connection) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM trash WHERE deleted_at < datetime('now', ?1)", [format!("-{DAYS} days")])
}

/// Remet à sa place un élément de la corbeille. `note` : ce qui n'a pas pu revenir exactement comme avant.
pub fn restore(c: &Connection, trash: i64) -> R<Value> {
    atomic(c, || {
        let (kind, payload): (String, String) = c.query_row("SELECT kind, payload FROM trash WHERE id=?1", [trash], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.ok_or_else(not_found)?;
        let mut p: Value = serde_json::from_str(&payload)?;
        let mut rows = |k: &str| match p[k].take() { Value::Array(a) => a, _ => vec![] };
        let out = match kind.as_str() {
            "espace" => {
                let (mut pages, mut revisions) = (rows("pages"), rows("revisions"));
                let space = put_back_all(c, "spaces", &mut [p["space"].take()], &[])?;
                let id = *space.values().next().ok_or_else(|| bad("Élément de corbeille illisible"))?;
                restore_pages(c, &mut pages, &mut revisions, &space, id)?;
                if let Some(ig) = p["ignored"].as_str() { c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES (?1, ?2)", params![format!("ignore_{id}"), ig])?; }
                json!({"space_id": id})
            }
            "base" => {
                let (mut tables, mut columns, mut relations, modules) = (rows("tables"), rows("columns"), rows("relations"), rows("modules"));
                let mut db = p["db"].take();
                let name = db["name"].as_str().unwrap_or("Base").to_string();
                let (mut free, mut n) = (name.clone(), 2);
                while c.prepare_cached("SELECT 1 FROM dbs WHERE name=?1 COLLATE NOCASE")?.exists([&free])? { free = format!("{name} (restaurée{})", if n == 2 { String::new() } else { format!(" {n}") }); n += 1; }
                db["name"] = json!(free);
                let dbs = put_back_all(c, "dbs", &mut [db], &[])?;
                let tables = put_back_all(c, "db_tables", &mut tables, &[("db_id", &dbs)])?;
                put_back_all(c, "db_columns", &mut columns, &[("table_id", &tables)])?;
                put_back_all(c, "db_relations", &mut relations, &[("db_id", &dbs)])?;
                let known = self::columns(c, "db_modules")?;
                let id = *dbs.values().next().ok_or_else(|| bad("Élément de corbeille illisible"))?;
                for mut m in modules { m["db_id"] = json!(id); put_back(c, "db_modules", &m, &known)?; }
                json!({"db_id": id, "note": if free != name { Some(format!("Une base « {name} » existe déjà : celle-ci est restaurée sous le nom « {free} ».")) } else { None }})
            }
            _ => {
                let (mut pages, mut revisions, children) = (rows("pages"), rows("revisions"), rows("children"));
                restore_page(c, &mut pages, &mut revisions, &children, &p["places"])?
            }
        };
        c.execute("DELETE FROM trash WHERE id=?1", [trash])?;
        Ok(out)
    })
}

/// Réinsère des pages (parents d'abord) et leur historique ; `space` : espace où elles reviennent.
fn restore_pages(c: &Connection, pages: &mut [Value], revisions: &mut [Value], spaces: &HashMap<i64, i64>, space: i64) -> R<HashMap<i64, i64>> {
    // Une page peut citer un parent réinséré après elle : les rattachements sont faits à la fin
    let parents: Vec<Option<i64>> = pages.iter_mut().map(|p| p["parent_id"].take().as_i64()).collect();
    for p in pages.iter_mut() { if p["space_id"].is_i64() { p["space_id"] = json!(space); } }
    let old: Vec<i64> = pages.iter().filter_map(|p| p["id"].as_i64()).collect();
    let ids = put_back_all(c, "pages", pages, &[("space_id", spaces)])?;
    for (id, parent) in old.iter().zip(parents) {
        let Some(parent) = parent else { continue };
        c.prepare_cached("UPDATE pages SET parent_id=(SELECT id FROM pages WHERE id=?1) WHERE id=?2")?.execute(params![ids.get(&parent).unwrap_or(&parent), ids[id]])?;
    }
    put_back_all(c, "page_revisions", revisions, &[("page_id", &ids)])?;
    for (p, id) in pages.iter().zip(&old) {
        let content = p["content"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(json!({}));
        crate::api::save_refs(c, ids[id], &content)?;
    }
    Ok(ids)
}

fn restore_page(c: &Connection, pages: &mut [Value], revisions: &mut [Value], children: &[Value], places: &Value) -> R<Value> {
    let top = pages.first().ok_or_else(|| bad("Élément de corbeille illisible"))?.clone();
    let (template, parent, space) = (top["is_template"] == 1, top["parent_id"].as_i64(), top["space_id"].as_i64());
    let mut notes = vec![];
    // Espace supprimé entre-temps : la page revient dans le premier espace
    let there = |sql: &str, id: i64| c.query_row(sql, [id], |r| r.get::<_, i64>(0)).optional();
    let parent_space = match parent { Some(p) => there("SELECT COALESCE(space_id,0) FROM pages WHERE id=?1", p)?.filter(|s| *s != 0), None => None };
    let space = match (parent_space, space) {
        (Some(s), _) => s, // le parent a pu changer d'espace : la page le suit
        (None, Some(s)) if there("SELECT id FROM spaces WHERE id=?1", s)?.is_some() => s,
        (None, _) if template => 0,
        (None, _) => {
            notes.push("son espace n'existe plus, elle est revenue dans le premier espace".to_string());
            c.query_row("SELECT id FROM spaces ORDER BY position, id LIMIT 1", [], |r| r.get(0)).optional()?.ok_or_else(|| bad("Créez d'abord un espace : celui de cette page n'existe plus."))?
        }
    };
    if parent.is_some() && parent_space.is_none() && !template { notes.push("l'élément qui la contenait n'existe plus, elle est à la racine de l'espace".to_string()); }
    let old: Vec<(i64, bool)> = pages.iter().filter_map(|p| Some((p["id"].as_i64()?, p["kind"] == "dossier" || p["kind"] == "fichier"))).collect();
    let ids = restore_pages(c, pages, revisions, &HashMap::new(), space)?;
    let id = ids[&old[0].0];
    // Projet sur OneDrive : dossiers et documents sont suivis de nouveau
    for (o, on_disk) in &old {
        if !on_disk { continue; }
        crate::fichiers::restored(c, ids[o], places[o.to_string()].as_str()).map_err(bad)?;
    }
    // Les éléments remontés d'un niveau à la suppression retournent dans le dossier, sauf ceux déplacés depuis
    for k in children {
        let (Some(k), Some(pos)) = (k["id"].as_i64(), k["position"].as_i64()) else { continue };
        let still = c.prepare_cached("SELECT 1 FROM pages a JOIN pages d ON d.id=?2 WHERE a.id=?1 AND a.parent_id IS d.parent_id AND a.space_id IS d.space_id")?.exists([k, id])?;
        if !still { continue; }
        let before = crate::fichiers::before_change(c, k);
        c.execute("UPDATE pages SET parent_id=?1, position=?2 WHERE id=?3", [id, pos, k])?;
        crate::fichiers::after_change(c, k, before).map_err(bad)?;
    }
    Ok(json!({"page_id": id, "space_id": space, "template": template, "note": if notes.is_empty() { None } else { Some(format!("Page restaurée : {}.", notes.join(" ; "))) }}))
}

async fn list(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    purge(&c)?;
    let rows: Vec<Value> = c.prepare("SELECT id, kind, title, space_name, pages, deleted_by, deleted_at, CAST(julianday(deleted_at, ?1)-julianday('now')+0.999 AS INTEGER) FROM trash ORDER BY id DESC")?
        .query_map([format!("+{DAYS} days")], |r| Ok(json!({
            "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?, "space": r.get::<_, String>(3)?, "pages": r.get::<_, i64>(4)?,
            "deleted_by": r.get::<_, String>(5)?, "deleted_at": r.get::<_, String>(6)?, "days_left": r.get::<_, i64>(7)?,
        })))?.collect::<Result<_, _>>()?;
    Ok(Json(json!(rows)))
}

async fn restore_route(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    Ok(Json(restore(&s.db.lock().unwrap(), id)?))
}

async fn remove(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    if s.db.lock().unwrap().execute("DELETE FROM trash WHERE id=?1", [id])? == 0 { return Err(not_found()); }
    Ok(Json(json!({"ok": true})))
}

async fn empty(State(s): State<AppState>, headers: HeaderMap) -> R<Json<Value>> {
    let n = s.db.lock().unwrap().execute("DELETE FROM trash", [])?;
    crate::say!("Corbeille vidée par {} : {n} élément(s)", user_of(&headers));
    Ok(Json(json!({"deleted": n})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Db, open_memory};

    fn page(c: &Connection, space: i64, parent: Option<i64>, title: &str, kind: &str, content: Value) -> i64 {
        crate::api::insert_page(c, &serde_json::from_value(json!({"title": title, "space_id": space, "parent_id": parent, "kind": kind, "content": content})).unwrap()).unwrap()
    }
    fn setup() -> (Db, i64) {
        let db = open_memory().unwrap();
        db.lock().unwrap().execute("INSERT INTO spaces(name) VALUES ('S')", []).unwrap();
        (db, 1)
    }
    fn one<T: rusqlite::types::FromSql>(c: &Connection, sql: &str) -> T { c.query_row(sql, [], |r| r.get(0)).unwrap() }

    #[test]
    fn page_comes_back_with_its_children_history_and_links() {
        let (db, s) = setup();
        let c = db.lock().unwrap();
        let a = page(&c, s, None, "A", "prog", json!({"blocks": [{"id": "x", "type": "text", "text": "voir [[ve:SOC]]"}]}));
        let b = page(&c, s, Some(a), "B", "libre", json!({"blocks": []}));
        crate::api::write_page(&c, b, &serde_json::from_value(json!({"title": "B2"})).unwrap()).unwrap();
        let refs: i64 = one(&c, "SELECT COUNT(*) FROM page_refs");
        let t = delete_page(&c, a, "Nico").unwrap();
        assert_eq!(one::<i64>(&c, "SELECT COUNT(*) FROM pages"), 0);
        // Un nouvel identifiant n'empiète jamais sur celui d'une page en corbeille
        assert!(page(&c, s, None, "C", "libre", json!({})) > b);
        let r = restore(&c, t).unwrap();
        assert_eq!(r["page_id"], a);
        assert_eq!(one::<i64>(&c, &format!("SELECT parent_id FROM pages WHERE id={b}")), a);
        assert_eq!(one::<String>(&c, &format!("SELECT title FROM page_revisions WHERE page_id={b}")), "B");
        assert!(refs > 0 && one::<i64>(&c, "SELECT COUNT(*) FROM page_refs") == refs);
        assert_eq!(one::<i64>(&c, "SELECT COUNT(*) FROM trash"), 0);
        assert!(restore(&c, t).is_err());
    }

    #[test]
    fn folder_takes_back_what_was_inside() {
        let (db, s) = setup();
        let c = db.lock().unwrap();
        let d = page(&c, s, None, "D", "dossier", json!({"folder": {}}));
        let (a, b) = (page(&c, s, Some(d), "A", "libre", json!({})), page(&c, s, Some(d), "B", "libre", json!({})));
        let t = delete_page(&c, d, "").unwrap();
        assert_eq!(one::<i64>(&c, "SELECT COUNT(*) FROM pages WHERE parent_id IS NULL"), 2);
        c.execute("UPDATE pages SET parent_id=?1 WHERE id=?2", [a, b]).unwrap(); // rangée ailleurs depuis
        restore(&c, t).unwrap();
        assert_eq!(one::<i64>(&c, &format!("SELECT parent_id FROM pages WHERE id={a}")), d);
        assert_eq!(one::<i64>(&c, &format!("SELECT parent_id FROM pages WHERE id={b}")), a);
    }

    #[test]
    fn missing_parent_or_space() {
        let (db, s) = setup();
        let c = db.lock().unwrap();
        let a = page(&c, s, None, "A", "libre", json!({}));
        let b = page(&c, s, Some(a), "B", "libre", json!({}));
        let tb = delete_page(&c, b, "").unwrap();
        delete_page(&c, a, "").unwrap();
        let r = restore(&c, tb).unwrap();
        assert!(r["note"].as_str().unwrap().contains("racine"));
        let tb = delete_page(&c, b, "").unwrap();
        delete_space(&c, s, "").unwrap();
        assert!(restore(&c, tb).is_err());
        c.execute("INSERT INTO spaces(id, name) VALUES (9, 'Autre')", []).unwrap();
        assert_eq!(restore(&c, tb).unwrap()["space_id"], 9);
    }

    #[test]
    fn space_comes_back_even_if_its_number_was_reused() {
        let (db, s) = setup();
        let c = db.lock().unwrap();
        let a = page(&c, s, None, "A", "libre", json!({}));
        page(&c, s, Some(a), "B", "libre", json!({}));
        let t = delete_space(&c, s, "").unwrap();
        c.execute("INSERT INTO spaces(id, name) VALUES (?1, 'Nouveau')", [s]).unwrap();
        let id = restore(&c, t).unwrap()["space_id"].as_i64().unwrap();
        assert_ne!(id, s);
        assert_eq!(one::<i64>(&c, &format!("SELECT COUNT(*) FROM pages WHERE space_id={id}")), 2);
    }

    #[test]
    fn database_comes_back_beside_a_new_one_of_the_same_name() {
        let (db, _) = setup();
        let c = db.lock().unwrap();
        c.execute_batch("INSERT INTO dbs(id,name) VALUES (1,'X'); INSERT INTO db_tables(id,db_id,name,x) VALUES (5,1,'T',1.5); INSERT INTO db_columns(table_id,name) VALUES (5,'C'); INSERT INTO db_modules(db_id,name) VALUES (1,'M');").unwrap();
        let t = delete_db(&c, 1, "").unwrap();
        c.execute_batch("INSERT INTO dbs(id,name) VALUES (1,'X'); INSERT INTO db_tables(id,db_id,name) VALUES (5,1,'U');").unwrap();
        let r = restore(&c, t).unwrap();
        assert_ne!(r["db_id"], 1);
        assert_eq!(one::<String>(&c, "SELECT d.name||t.name||c.name||m.name||t.x FROM db_columns c JOIN db_tables t ON t.id=c.table_id JOIN dbs d ON d.id=t.db_id JOIN db_modules m ON m.db_id=d.id"), "X (restaurée)TCM1.5");
    }

    #[test]
    fn purged_after_thirty_days() {
        let (db, s) = setup();
        let c = db.lock().unwrap();
        for t in ["A", "B"] { delete_page(&c, page(&c, s, None, t, "libre", json!({})), "").unwrap(); }
        c.execute("UPDATE trash SET deleted_at=datetime('now','-31 days') WHERE title='A'", []).unwrap();
        assert_eq!(purge(&c).unwrap(), 1);
        assert_eq!(one::<String>(&c, "SELECT title FROM trash"), "B");
    }

    #[test]
    fn document_of_a_project_is_followed_again() {
        let root = std::env::temp_dir().join(format!("silverdoc-test-corbeille-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("D")).unwrap();
        std::fs::write(root.join("D/a.txt"), "x").unwrap();
        let (db, s) = setup();
        let c = db.lock().unwrap();
        c.execute("UPDATE spaces SET meta=?1", [json!({"type": "projet", "root": root.to_string_lossy()}).to_string()]).unwrap();
        let adopt = || crate::fichiers::auto_adopt(&c, s, &crate::fichiers::Disk::read(&root)).unwrap().0;
        assert_eq!(adopt(), 2);
        let (d, a): (i64, i64) = (one(&c, "SELECT id FROM pages WHERE kind='dossier'"), one(&c, "SELECT id FROM pages WHERE kind='fichier'"));
        let ta = delete_page(&c, a, "").unwrap();
        assert_eq!(adopt(), 0);
        restore(&c, ta).unwrap();
        assert!(crate::fichiers::file_path(&c, a).unwrap().is_file());
        // Dossier supprimé : son document remonte sur le disque, et y retourne à la restauration
        let td = delete_page(&c, d, "").unwrap();
        assert!(root.join("a.txt").is_file() && !root.join("D/a.txt").exists());
        assert_eq!(adopt(), 0);
        restore(&c, td).unwrap();
        assert!(root.join("D/a.txt").is_file() && !root.join("a.txt").exists());
        assert_eq!(adopt(), 0);
        // Document supprimé puis son dossier : restauré seul, il revient à la racine du projet
        let ta = delete_page(&c, a, "").unwrap();
        delete_page(&c, d, "").unwrap();
        restore(&c, ta).unwrap();
        assert_eq!(crate::fichiers::file_path(&c, a).unwrap(), root.join("a.txt"));
        assert!(root.join("a.txt").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }
}

//! Nettoyage de la base, à la demande : versions très anciennes des pages et images que plus rien n'utilise.
//! Un aperçu chiffré est toujours donné avant, et une sauvegarde complète est faite juste avant d'effacer.
use crate::api::{AppState, R, atomic, bad, user_of};
use axum::{Json, Router, extract::{Query, State}, http::HeaderMap, routing::get};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::HashSet;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/cleanup", get(preview).post(run))
}

/// Versions toujours gardées pour chaque page, quel que soit leur âge.
const KEEP: i64 = 10;

#[derive(serde::Deserialize)]
struct Q {
    /// Âge minimal des versions effacées, en mois
    #[serde(default = "one_year")]
    months: i64,
}
fn one_year() -> i64 { 12 }

/// Numéros d'images cités dans un texte JSON (y compris un JSON rangé dans une chaîne, comme dans la corbeille).
fn cited(text: &str, out: &mut HashSet<i64>) {
    for key in ["image_id", "logo_id", "/api/images/"] {
        for (i, _) in text.match_indices(key) {
            let digits: String = text[i + key.len()..].trim_start_matches(['\\', '"', ':', ' ']).chars().take_while(char::is_ascii_digit).collect();
            if let Ok(n) = digits.parse() { out.insert(n); }
        }
    }
}

fn numbers(v: &Value, out: &mut HashSet<i64>) {
    match v {
        Value::Number(n) => out.extend(n.as_i64()),
        Value::Array(a) => a.iter().for_each(|x| numbers(x, out)),
        Value::Object(o) => o.values().for_each(|x| numbers(x, out)),
        _ => {}
    }
}

/// Versions à effacer : plus vieilles que `months` mois, au-delà des dix dernières de leur page.
fn old_revisions(c: &Connection, months: i64) -> rusqlite::Result<(HashSet<i64>, i64)> {
    let mut st = c.prepare(
        "SELECT id, length(content) FROM (SELECT id, content, created_at, ROW_NUMBER() OVER (PARTITION BY page_id ORDER BY id DESC) AS n FROM page_revisions) WHERE n>?1 AND created_at < datetime('now', ?2)",
    )?;
    let rows: Vec<(i64, i64)> = st.query_map(params![KEEP, format!("-{months} months")], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let size = rows.iter().map(|r| r.1).sum();
    Ok((rows.into_iter().map(|r| r.0).collect(), size))
}

/// Images qui ne sont citées nulle part : ni page, ni version gardée, ni corbeille, ni brouillon, ni réglage.
fn unused_images(c: &Connection, dropped: &HashSet<i64>) -> rusqlite::Result<(Vec<i64>, i64)> {
    let mut used = HashSet::new();
    for sql in ["SELECT content FROM pages", "SELECT doc FROM pages", "SELECT payload FROM trash", "SELECT data FROM drafts", "SELECT meta FROM spaces"] {
        let mut st = c.prepare(sql)?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? { cited(r.get_ref(0)?.as_str().unwrap_or(""), &mut used); }
    }
    let mut st = c.prepare("SELECT id, content FROM page_revisions")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? { if !dropped.contains(&r.get(0)?) { cited(r.get_ref(1)?.as_str().unwrap_or(""), &mut used); } }
    // Réglages (logos, images du template d'export) : dans le doute, tout nombre compte comme une image citée
    let mut st = c.prepare("SELECT value FROM settings")?;
    for v in st.query_map([], |r| r.get::<_, String>(0))? { numbers(&serde_json::from_str(&v?).unwrap_or(Value::Null), &mut used); }
    // Une image d'aujourd'hui vient peut-être d'être collée dans une page pas encore enregistrée
    let mut st = c.prepare("SELECT id, length(data) FROM images WHERE created_at < datetime('now','-1 day')")?;
    let rows: Vec<(i64, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let free: Vec<(i64, i64)> = rows.into_iter().filter(|(id, _)| !used.contains(id)).collect();
    Ok((free.iter().map(|x| x.0).collect(), free.iter().map(|x| x.1).sum()))
}

fn db_size(c: &Connection) -> rusqlite::Result<i64> {
    c.query_row("SELECT page_count*page_size FROM pragma_page_count, pragma_page_size", [], |r| r.get(0))
}

async fn preview(State(s): State<AppState>, Query(q): Query<Q>) -> R<Json<Value>> {
    let db = s.db.clone();
    // Lecture de toute la base : sur sa propre connexion, l'interface reste utilisable
    tokio::task::spawn_blocking(move || {
        let c = db.reader()?;
        let (revs, rev_bytes) = old_revisions(&c, q.months.max(1))?;
        let (imgs, img_bytes) = unused_images(&c, &revs)?;
        Ok(Json(json!({"revisions": revs.len(), "revisions_bytes": rev_bytes, "images": imgs.len(), "images_bytes": img_bytes, "db_bytes": db_size(&c)?, "keep": KEEP})))
    }).await?
}

fn clean(c: &Connection, months: i64) -> R<(usize, usize)> {
    atomic(c, || {
        let (revs, _) = old_revisions(c, months)?;
        let (imgs, _) = unused_images(c, &revs)?;
        let mut st = c.prepare("DELETE FROM page_revisions WHERE id=?1")?;
        for id in &revs { st.execute([id])?; }
        let mut st = c.prepare("DELETE FROM images WHERE id=?1")?;
        for id in &imgs { st.execute([id])?; }
        Ok((revs.len(), imgs.len()))
    })
}

async fn run(State(s): State<AppState>, headers: HeaderMap, Query(q): Query<Q>) -> R<Json<Value>> {
    let (db, user) = (s.db.clone(), user_of(&headers));
    tokio::task::spawn_blocking(move || {
        let c = db.lock().unwrap();
        let backup = match c.path().filter(|p| !p.is_empty()) {
            Some(p) => crate::db::backup(&c, p, "avant-nettoyage").map_err(|e| bad(format!("Sauvegarde impossible avant le nettoyage, rien n'a été effacé : {e}")))?,
            None => String::new(),
        };
        let before = db_size(&c)?;
        let (revs, imgs) = clean(&c, q.months.max(1))?;
        // Rend la place au disque ; un export en cours peut l'empêcher, ce sera pour la prochaine fois
        if revs + imgs > 0 { let _ = c.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);"); }
        let freed = (before - db_size(&c)?).max(0);
        crate::say!("Nettoyage par {user} : {revs} version(s), {imgs} image(s), {freed} octets rendus");
        Ok(Json(json!({"revisions": revs, "images": imgs, "freed": freed, "backup": backup})))
    }).await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_nothing_uses_is_removed() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        for i in 1..=10 { c.execute("INSERT INTO images(id, mime, data, created_at) VALUES (?1, 'image/png', x'00', CASE WHEN ?1=9 THEN datetime('now') ELSE '2020-01-01' END)", [i]).unwrap(); }
        c.execute("INSERT INTO spaces(id, name) VALUES (1, 'S')", []).unwrap();
        let shot = |i: i64| json!({"blocks": [{"id": "a", "type": "screenshot", "image_id": i}]});
        let page = |t: &str, i: i64| crate::api::insert_page(&c, &serde_json::from_value(json!({"title": t, "space_id": 1, "content": shot(i)})).unwrap()).unwrap();
        let (a, b) = (page("A", 1), page("B", 2));
        crate::corbeille::delete_page(&c, b, "").unwrap();
        c.execute("INSERT INTO drafts(page_id, user, base_rev, data) VALUES (?1, 'x', 1, ?2)", params![a, json!({"content": shot(3)}).to_string()]).unwrap();
        c.execute("INSERT INTO settings(key, value) VALUES ('template_cdc', ?1), ('cartouche', ?2)", [json!({"images": {"cover": 4}}).to_string(), json!({"logo_id": 5}).to_string()]).unwrap();
        // 12 versions : la 1re et la 2e dépassent les dix dernières, seule la 1re est ancienne
        for i in 0..12 { c.execute("INSERT INTO page_revisions(page_id, title, content, created_at) VALUES (?1, 'v', ?2, ?3)", params![a, shot(if i == 0 { 6 } else if i == 3 { 7 } else { 1 }).to_string(), if i == 0 || i == 3 { "2020-01-01" } else { "2999-01-01" }]).unwrap(); }
        assert_eq!(clean(&c, 12).unwrap(), (1, 3)); // images 6 (version effacée), 8 et 10
        let left: Vec<i64> = c.prepare("SELECT id FROM images ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
        assert_eq!(left, [1, 2, 3, 4, 5, 7, 9]);
        assert_eq!(clean(&c, 12).unwrap(), (0, 0));
    }
}

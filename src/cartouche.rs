//! Réglages généraux : logo de l'application (clé `cartouche`, nom historique) et thèmes des schémas.
//! La mise en page des exports est dans `doc.rs` (template unique « Cahier des charges »).
use crate::api::{AppState, R, bad};
use axum::{Json, Router, extract::State, routing::get};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/settings/cartouche", get(get_conf).put(put_conf))
        .route("/api/settings/diagram-themes", get(get_themes).put(put_themes))
}

pub fn default_conf() -> Value {
    json!({ "logo_id": null })
}

pub fn load_conf(c: &Connection) -> Value {
    let mut conf = default_conf();
    if let Ok(Some(s)) = c.query_row("SELECT value FROM settings WHERE key='cartouche'", [], |r| r.get::<_, String>(0)).optional() {
        if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&s) {
            for (k, v) in m { conf[k] = v; }
        }
    }
    conf
}

async fn get_conf(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    Ok(Json(json!({"conf": load_conf(&c), "default": default_conf()})))
}

async fn put_conf(State(s): State<AppState>, Json(b): Json<Value>) -> R<Json<Value>> {
    if !b.is_object() {
        return Err(bad("Réglages invalides"));
    }
    let c = s.db.lock().unwrap();
    c.execute("INSERT INTO settings(key, value) VALUES ('cartouche', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [b.to_string()])?;
    Ok(Json(json!({"ok": true})))
}

/// Thèmes de schémas enregistrés (« Mes thèmes ») et thème par défaut des nouveaux schémas.
async fn get_themes(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let v = c
        .query_row("SELECT value FROM settings WHERE key='diagram_themes'", [], |r| r.get::<_, String>(0))
        .optional()?
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or_else(|| json!({"themes": [], "default": null}));
    Ok(Json(v))
}

async fn put_themes(State(s): State<AppState>, Json(b): Json<Value>) -> R<Json<Value>> {
    if !b.get("themes").is_some_and(Value::is_array) {
        return Err(bad("Format attendu : {themes: [...], default}"));
    }
    let txt = b.to_string();
    if txt.len() > 512 * 1024 {
        return Err(bad("Trop de thèmes enregistrés"));
    }
    let c = s.db.lock().unwrap();
    c.execute("INSERT INTO settings(key, value) VALUES ('diagram_themes', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [txt])?;
    Ok(Json(json!({"ok": true})))
}

//! Cartouches d'en-tête et de pied de page des exports Word et PDF.
//! Configuration stockée dans `settings` (clé `cartouche`), avec des variables {titre}, {module}…
use crate::api::{AppState, R, bad, enrich, page_row};
use axum::{Json, Router, extract::{Query, State}, routing::get};
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{Value, json};

pub const VARIABLES: &[(&str, &str)] = &[
    ("titre", "Titre de la page (ou nom de l'espace)"),
    ("code", "Code (menu, programme, VE…)"),
    ("type", "Type de page"),
    ("module", "Module concerné"),
    ("espace", "Espace de documentation"),
    ("auteur", "Créé par"),
    ("cree_le", "Date de création"),
    ("modifie_par", "Dernière modification par"),
    ("modifie_le", "Date de dernière modification"),
    ("societe", "Nom de la société (réglage)"),
    ("date_export", "Date de l'export"),
    ("version", "Version de la page (V1.0, puis +1 à chaque modification enregistrée)"),
    ("page", "Numéro de page"),
    ("pages", "Nombre total de pages"),
];

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/settings/cartouche", get(get_conf).put(put_conf))
        .route("/api/cartouche", get(resolved))
        .route("/api/settings/diagram-themes", get(get_themes).put(put_themes))
}

pub fn default_conf() -> Value {
    json!({
        "enabled": true,
        "theme": "moderne",
        "accent": "#2563eb",
        "logo_id": null,
        "societe": "",
        "header": ["{societe}", "{titre}\n{type} {code}", "Module : {module}"],
        "footer": ["Créé le {cree_le} par {auteur}", "Modifié le {modifie_le} par {modifie_par}", "Page {page} / {pages}"],
    })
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
    let vars: Vec<Value> = VARIABLES.iter().map(|(k, l)| json!({"key": k, "label": l})).collect();
    Ok(Json(json!({"conf": load_conf(&c), "variables": vars, "default": default_conf()})))
}

async fn put_conf(State(s): State<AppState>, Json(b): Json<Value>) -> R<Json<Value>> {
    let three = |k: &str| b.get(k).and_then(Value::as_array).is_some_and(|a| a.len() == 3 && a.iter().all(Value::is_string));
    if !three("header") || !three("footer") {
        return Err(bad("En-tête et pied de page : 3 cases de texte chacun"));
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

fn fr_date(c: &Connection, ts: &str) -> String {
    if ts.is_empty() { return String::new(); }
    c.query_row("SELECT strftime('%d/%m/%Y', ?1, 'localtime')", [ts], |r| r.get::<_, Option<String>>(0)).ok().flatten().unwrap_or_default()
}

/// Valeurs des variables pour une page ou un espace.
pub fn values(c: &Connection, page: Option<i64>, space: Option<i64>) -> R<Vec<(String, String)>> {
    let conf = load_conf(c);
    let today: String = c.query_row("SELECT strftime('%d/%m/%Y','now','localtime')", [], |r| r.get(0))?;
    let mut v: Vec<(String, String)> = vec![("societe".into(), conf["societe"].as_str().unwrap_or("").into()), ("date_export".into(), today)];
    let s = |x: &Value, k: &str| x[k].as_str().unwrap_or("").to_string();
    if let Some(id) = page {
        let mut p = page_row(c, id)?.ok_or_else(|| bad("Page introuvable"))?;
        enrich(c, &mut p)?;
        let space_name: String = p["space_id"].as_i64().and_then(|sid| c.query_row("SELECT name FROM spaces WHERE id=?1", [sid], |r| r.get(0)).ok()).unwrap_or_default();
        v.extend([
            ("titre".into(), s(&p, "title")), ("code".into(), s(&p, "code")),
            ("type".into(), crate::export::kind_label(p["kind"].as_str().unwrap_or("")).to_string()),
            ("module".into(), s(&p, "module_effectif")), ("espace".into(), space_name),
            ("auteur".into(), s(&p, "created_by")), ("cree_le".into(), fr_date(c, &s(&p, "created_at"))),
            ("modifie_par".into(), s(&p, "updated_by")), ("modifie_le".into(), fr_date(c, &s(&p, "updated_at"))),
            ("version".into(), format!("V{}.0", 1 + c.query_row("SELECT COUNT(*) FROM page_revisions WHERE page_id=?1", [id], |r| r.get::<_, i64>(0))?)),
        ]);
    } else if let Some(id) = space {
        let name: String = c.query_row("SELECT name FROM spaces WHERE id=?1", [id], |r| r.get(0)).map_err(|_| bad("Espace introuvable"))?;
        let (mn, mx): (Option<String>, Option<String>) = c.query_row("SELECT MIN(created_at), MAX(updated_at) FROM pages WHERE space_id=?1 AND is_template=0", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let last_by: String = c.query_row("SELECT updated_by FROM pages WHERE space_id=?1 AND is_template=0 ORDER BY updated_at DESC LIMIT 1", [id], |r| r.get(0)).optional()?.unwrap_or_default();
        v.extend([
            ("titre".into(), name.clone()), ("code".into(), String::new()), ("type".into(), "Documentation".into()),
            ("module".into(), name.clone()), ("espace".into(), name), ("auteur".into(), String::new()),
            ("cree_le".into(), fr_date(c, &mn.unwrap_or_default())), ("modifie_par".into(), last_by),
            ("modifie_le".into(), fr_date(c, &mx.unwrap_or_default())), ("version".into(), String::new()),
        ]);
    }
    Ok(v)
}

/// Remplace les variables (sauf {page} et {pages}, gérées par Word / le navigateur).
/// Une ligne dont toutes les variables sont vides disparaît ; sinon une valeur vide devient « — ».
pub fn fill(tpl: &str, vals: &[(String, String)]) -> String {
    tpl.lines().filter_map(|line| {
        let (mut out, mut any, mut filled) = (line.to_string(), false, false);
        for (k, val) in vals {
            let t = format!("{{{k}}}");
            if out.contains(&t) {
                any = true;
                filled |= !val.trim().is_empty();
                out = out.replace(&t, if val.trim().is_empty() { "—" } else { val });
            }
        }
        if line.contains("{page") { any = true; filled = true; }
        (!any || filled).then(|| out.trim().to_string())
    }).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// Cartouche prêt à imprimer.
pub struct Cart {
    pub enabled: bool,
    /// « moderne », « bandeau », « classique » ou « verre »
    pub theme: String,
    /// Couleur d'accent, sans « # » (ex. 2563EB)
    pub accent: String,
    pub logo: Option<i64>,
    pub header: Vec<String>,
    pub footer: Vec<String>,
    /// Valeurs des variables (titre, module, auteur, version…) pour le thème « verre ».
    pub vals: Vec<(String, String)>,
}

impl Cart {
    pub fn val(&self, k: &str) -> &str { self.vals.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str()).unwrap_or("") }
}

impl Cart {
    #[allow(dead_code)]
    pub fn off() -> Cart { Cart { enabled: false, theme: "moderne".into(), accent: "2563EB".into(), logo: None, header: vec![], footer: vec![], vals: vec![] } }
}

pub fn resolve(c: &Connection, page: Option<i64>, space: Option<i64>) -> R<Cart> {
    let conf = load_conf(c);
    let vals = values(c, page, space)?;
    let cells = |k: &str| conf[k].as_array().map(|a| a.iter().map(|x| fill(x.as_str().unwrap_or(""), &vals)).collect()).unwrap_or_else(|| vec![String::new(); 3]);
    let accent: String = conf["accent"].as_str().unwrap_or("#2563eb").trim_start_matches('#').chars().filter(|c| c.is_ascii_hexdigit()).take(6).collect();
    let theme = match conf["theme"].as_str().unwrap_or("moderne") { t @ ("moderne" | "bandeau" | "classique" | "verre") => t.to_string(), _ => "moderne".into() };
    Ok(Cart {
        enabled: conf["enabled"].as_bool().unwrap_or(true),
        theme,
        accent: if accent.len() == 6 { accent.to_uppercase() } else { "2563EB".into() },
        logo: conf["logo_id"].as_i64(),
        header: cells("header"),
        footer: cells("footer"),
        vals,
    })
}

#[derive(Deserialize)]
struct Q {
    page: Option<i64>,
    space: Option<i64>,
}

async fn resolved(State(s): State<AppState>, Query(q): Query<Q>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let k = resolve(&c, q.page, q.space)?;
    Ok(Json(json!({"enabled": k.enabled, "theme": k.theme, "accent": format!("#{}", k.accent), "logo_id": k.logo, "header": k.header, "footer": k.footer, "fields": k.vals.iter().map(|(a, b)| (a.clone(), Value::from(b.clone()))).collect::<serde_json::Map<String, Value>>()})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fill_cleans_empty() {
        let v = vec![("titre".to_string(), "Saisie".to_string()), ("auteur".to_string(), String::new()), ("module".to_string(), String::new())];
        assert_eq!(fill("{titre}\nCréé par {auteur}", &v), "Saisie");
        assert_eq!(fill("{titre} par {auteur}", &v), "Saisie par —");
        assert_eq!(fill("Module : {module}", &v), "");
        assert_eq!(fill("Page {page} / {pages}", &v), "Page {page} / {pages}");
    }
}

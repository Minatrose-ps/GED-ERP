//! Import automatique de pages générées par Copilot (format `silverdoc-pages/1`).
use crate::api::{AppState, PageIn, R, bad, insert_page, page_row, user_of, write_page};
use crate::md::{IdGen, to_blocks};
use axum::{Json, Router, extract::{Query, State}, routing::post};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

const KINDS: &[&str] = &["libre", "menu", "prog", "ve", "param", "ecran", "procedure", "dossier"];

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/import/pages", post(import))
}

#[derive(Deserialize)]
struct Q {
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    space_id: Option<i64>,
}

fn st<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("").trim()
}

fn normalize_kind(k: &str) -> Option<&'static str> {
    let k = k.trim().to_lowercase();
    let k = match k.as_str() {
        "" | "page" => "libre",
        "programme" | "program" | "programmes" => "prog",
        "variable" | "variable_environnement" | "env" => "ve",
        "parametrage" | "paramétrage" | "table_parametrage" => "param",
        "screen" => "ecran",
        "procédure" | "mode_operatoire" => "procedure",
        "folder" | "rubrique" | "libelle" | "libellé" => "dossier",
        other => other,
    };
    KINDS.iter().find(|x| **x == k).copied()
}

/// Construit le contenu d'une page à partir de la description Copilot,
/// en conservant les captures et zones déjà dessinées si la page existe.
fn build_content(p: &Value, idx: usize, old: Option<&Value>, new_image: Option<i64>, caps: &std::collections::HashMap<String, i64>) -> Value {
    let mut ids = IdGen(0, format!("i{idx}_"));
    let mut blocks = to_blocks(st(p, "markdown"), &mut ids);
    // Captures placées dans le texte ([[capture:ID]]) : image et zones fournies dans pages[].screenshots
    let shots_def = p.get("screenshots").and_then(Value::as_array).cloned().unwrap_or_default();
    for b in blocks.iter_mut() {
        let Some(r) = b.get("ref").and_then(Value::as_str).map(String::from) else { continue };
        if b["type"] != "screenshot" { continue; }
        let def = shots_def.iter().find(|d| st(d, "id") == r);
        b["id"] = json!(format!("cap_{}", r.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect::<String>()));
        b["image_id"] = caps.get(&r).map(|v| json!(v)).unwrap_or(json!(null));
        // Sans image dans le fichier : on garde celle (et les zones) déjà posées sur la page
        if b["image_id"].is_null() {
            let bid = b["id"].clone();
            let prev = old.and_then(|o| o["blocks"].as_array()).and_then(|ob| ob.iter().find(|x| x["id"] == bid && x["image_id"].is_i64()).cloned());
            if let Some(prev) = prev { *b = prev; continue; }
        }
        if let Some(d) = def {
            if b["caption"].as_str().unwrap_or("").is_empty() { b["caption"] = json!(st(d, "caption")); }
            let zones: Vec<Value> = d.get("zones").and_then(Value::as_array).into_iter().flatten().enumerate().filter_map(|(k, z)| {
                let g = |key: &str| z.get(key).and_then(Value::as_f64).map(|v| v.clamp(0.0, 1.0));
                let n = z.get("n").and_then(Value::as_i64).unwrap_or(k as i64 + 1);
                Some(json!({"id": format!("z{n}"), "n": n, "x": g("x")?, "y": g("y")?, "w": g("w")?, "h": g("h")?, "label": st(z, "label")}))
            }).collect();
            b["zones"] = json!(zones);
        }
        b.as_object_mut().map(|o| o.remove("ref"));
    }
    let fields = p.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    let old_blocks = old.and_then(|o| o["blocks"].as_array()).cloned().unwrap_or_default();
    // Les captures placées dans le texte (cap_…) sont gérées avec le texte, pas dans « Écran et champs »
    let mut old_shots: Vec<Value> = old_blocks.iter().filter(|b| b["type"] == "screenshot" && !b["id"].as_str().unwrap_or("").starts_with("cap_")).cloned().collect();
    // Une capture ajoutée à la main ailleurs dans la page reste où elle est (voir `keep_manual`)
    if let Some(old) = old { if old_shots.iter().any(|b| from_import(old, b)) { old_shots.retain(|b| from_import(old, b)); } else if fields.is_empty() { old_shots.clear(); } }
    // Une capture fournie dans le fichier ne remplace qu'une capture vide (jamais une capture déjà posée).
    let has_old_image = old_shots.iter().any(|s| s["image_id"].is_i64());
    if new_image.is_some() && !has_old_image { old_shots.clear(); }
    let old_field = |name: &str| old_blocks.iter().find(|b| b["type"] == "field" && b["name"].as_str().map(|n| n.eq_ignore_ascii_case(name)).unwrap_or(false)).cloned();
    if !fields.is_empty() || !old_shots.is_empty() {
        let shot_id = old_shots.first().and_then(|s| s["id"].as_str()).map(String::from).unwrap_or_else(|| ids.next());
        blocks.push(json!({"id": ids.next(), "type": "heading", "level": 2, "text": "Écran et champs"}));
        let mut zones = vec![];
        let use_new = old_shots.is_empty() && new_image.is_some();
        let mut field_zone: Vec<Option<String>> = vec![];
        for f in &fields {
            let z = f.get("zone").filter(|_| use_new).and_then(|z| {
                let g = |k: &str| z.get(k).and_then(Value::as_f64).map(|v| v.clamp(0.0, 1.0));
                Some((g("x")?, g("y")?, g("w")?, g("h")?))
            });
            field_zone.push(z.map(|(x, y, w, h)| {
                let id = format!("z{}", zones.len() + 1);
                zones.push(json!({"id": id, "n": zones.len() + 1, "x": x, "y": y, "w": w, "h": h}));
                id
            }));
        }
        if old_shots.is_empty() {
            blocks.push(json!({"id": shot_id, "type": "screenshot", "image_id": new_image, "caption": st(p, "screen_caption"), "zones": zones}));
        } else {
            blocks.extend(old_shots.iter().cloned());
        }
        for (fi, f) in fields.iter().enumerate() {
            let name = st(f, "name");
            let prev = old_field(name).or_else(|| field_zone[fi].as_ref().map(|z| json!({"shot": shot_id, "zone": z})));
            blocks.push(json!({
                "id": ids.next(), "type": "field", "name": name,
                "shot": prev.as_ref().map(|b| b["shot"].clone()).unwrap_or(json!(shot_id)),
                "zone": prev.as_ref().map(|b| b["zone"].clone()).unwrap_or(json!(null)),
                "column": st(f, "column"), "mandatory": f.get("mandatory").and_then(Value::as_bool).unwrap_or(false),
                "default": st(f, "default"), "text": st(f, "description"),
            }));
        }
    }
    let mut deps = vec![];
    let uses = p.get("uses").cloned().unwrap_or(json!({}));
    for (key, kind) in [("ve", "ve"), ("param", "param"), ("menus", "menu"), ("programs", "prog"), ("screens", "ecran"), ("procedures", "procedure")] {
        for item in uses.get(key).and_then(Value::as_array).into_iter().flatten() {
            let (code, note) = match item {
                Value::String(s) => (s.trim().to_string(), String::new()),
                o => (st(o, "code").to_string(), st(o, "note").to_string()),
            };
            if !code.is_empty() {
                deps.push(json!({"kind": kind, "code": code, "note": note}));
            }
        }
    }
    let mut tables = vec![];
    for t in uses.get("tables").and_then(Value::as_array).into_iter().flatten() {
        let (table, usage, note) = match t {
            Value::String(s) => (s.trim().to_string(), String::new(), String::new()),
            o => (st(o, "table").to_string(), st(o, "usage").to_string(), st(o, "note").to_string()),
        };
        if !table.is_empty() {
            tables.push(json!({"table": table, "usage": usage, "note": note}));
        }
    }
    json!({"blocks": blocks, "meta": {"deps": deps, "tables": tables}})
}

/// Empreinte du contenu d'un bloc, sans son identifiant ni ses valeurs vides.
fn mark(b: &Value) -> String {
    let empty = |v: &Value| v.is_null() || *v == json!("") || *v == json!(false) || *v == json!([]);
    let kept: serde_json::Map<String, Value> = b.as_object().into_iter().flatten().filter(|(k, v)| *k != "id" && !empty(v)).map(|(k, v)| (k.clone(), v.clone())).collect();
    // FNV-1a : la même empreinte quelle que soit la version de SilverDoc
    let h = Value::Object(kept).to_string().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3));
    format!("{h:x}")
}

/// Ce bloc vient-il du dernier import (et non d'un ajout à la main) ? Les pages importées avant que
/// SilverDoc ne le note sont reconnues à la forme de leurs identifiants (« i0_12 », « cap_… »).
fn from_import(page: &Value, b: &Value) -> bool {
    let id = b["id"].as_str().unwrap_or("");
    match page["meta"]["import"]["blocks"].as_object() {
        Some(o) => o.contains_key(id),
        None => id.starts_with("cap_") || id.strip_prefix('i').and_then(|r| r.split_once('_')).is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())),
    }
}

/// Note dans la page ce que l'import a produit, pour reconnaître plus tard ce qui a été ajouté ou modifié à la main.
fn note_import(content: &mut Value) {
    let blocks: serde_json::Map<String, Value> = content["blocks"].as_array().into_iter().flatten().filter_map(|b| Some((b["id"].as_str()?.to_string(), json!(mark(b))))).collect();
    content["meta"]["import"] = json!({"blocks": blocks, "deps": content["meta"]["deps"], "tables": content["meta"]["tables"]});
}

/// Reprend dans le contenu importé ce qui a été fait à la main dans la page : blocs ajoutés (remis après le
/// même voisin), blocs modifiés que le fichier n'a pas changés, dépendances ajoutées.
/// Renvoie le nombre d'éléments gardés et de blocs modifiés des deux côtés (le fichier l'emporte).
fn keep_manual(old: &Value, new: &mut Value) -> (usize, usize) {
    let (mut kept, mut lost) = (0, 0);
    let marks = old["meta"]["import"]["blocks"].as_object();
    let mut blocks = match new["blocks"].take() { Value::Array(b) => b, _ => vec![] };
    let fresh: Vec<String> = blocks.iter().map(mark).collect();
    // Position de chaque bloc du fichier dans la page finale (les ajouts décalent les suivants)
    let mut at: Vec<usize> = (0..blocks.len()).collect();
    let mut used = vec![false; blocks.len()];
    let known: std::collections::HashSet<String> = old["blocks"].as_array().into_iter().flatten().flat_map(|b| [Some(mark(b)), b["id"].as_str().and_then(|i| marks?.get(i)?.as_str().map(String::from))]).flatten().collect();
    let mut last: Option<usize> = None; // dernier bloc du fichier dépassé
    let mut pos = 0;
    for b in old["blocks"].as_array().into_iter().flatten() {
        let id = b["id"].as_str().unwrap_or("");
        let special = b["type"] == "screenshot" || b["type"] == "field";
        if from_import(old, b) {
            let origin = marks.and_then(|m| m.get(id)).and_then(Value::as_str).map(String::from).unwrap_or_else(|| mark(b));
            let find = |ok: &dyn Fn(usize) -> bool| (0..fresh.len()).find(|&i| !used[i] && ok(i));
            let src = |i: usize| &blocks[at[i]];
            let hit = find(&|i| if special { src(i)["type"] == b["type"] && if b["type"] == "field" { src(i)["name"] == b["name"] } else { src(i)["id"] == b["id"] } } else { fresh[i] == origin })
                .or_else(|| if b["type"] == "heading" { find(&|i| src(i)["type"] == "heading" && src(i)["text"] == b["text"]) } else { None });
            let edited = !special && marks.is_some() && mark(b) != origin;
            match hit {
                Some(i) => {
                    used[i] = true;
                    if edited { let id = blocks[at[i]]["id"].take(); blocks[at[i]] = b.clone(); blocks[at[i]]["id"] = id; kept += 1; }
                    last = Some(i);
                    pos = at[i] + 1;
                }
                None => {
                    if edited { lost += 1; }
                    // Remplacé dans le fichier par un nouveau texte au même endroit : la suite se place après lui
                    let next = last.map_or(0, |l| l + 1);
                    if next < fresh.len() && !used[next] && blocks[at[next]]["type"] != "heading" && !known.contains(&fresh[next]) { used[next] = true; last = Some(next); pos = at[next] + 1; }
                }
            }
            continue;
        }
        // Ajouté à la main
        let blank = ["text", "items", "rows", "code", "image_id", "name", "data", "caption"].iter().all(|k| b[*k].is_null() || b[*k] == json!("") || b[*k] == json!([]));
        let there = blocks.iter().any(|n| n["id"] == b["id"] || (b["type"] == "field" && n["type"] == "field" && n["name"] == b["name"]));
        if blank || there { continue; }
        blocks.insert(pos, b.clone());
        for a in at.iter_mut().filter(|a| **a >= pos) { *a += 1; }
        pos += 1;
        kept += 1;
    }
    new["blocks"] = json!(blocks);
    for (list, key) in [("deps", "code"), ("tables", "table")] {
        let same = |a: &Value, b: &Value| a[key].as_str().unwrap_or("").eq_ignore_ascii_case(b[key].as_str().unwrap_or("")) && a["kind"] == b["kind"];
        let imported = old["meta"]["import"][list].as_array().cloned().unwrap_or_default();
        let mine: Vec<Value> = old["meta"][list].as_array().into_iter().flatten().filter(|d| !imported.iter().any(|i| same(i, d)) && !new["meta"][list].as_array().into_iter().flatten().any(|n| same(n, d))).cloned().collect();
        kept += mine.len();
        if let Some(a) = new["meta"][list].as_array_mut() { a.extend(mine); }
    }
    (kept, lost)
}

/// Décode une capture fournie en `data:image/png;base64,...` (ou base64 brut).
/// Une image citée par son nom de fichier (« 03-validation.png ») et non jointe à l'import.
fn is_file_name(src: &str) -> bool {
    !src.starts_with("data:") && src.len() < 260 && src.contains('.') && !src.contains(char::is_whitespace)
}

fn decode_image(src: &str) -> Result<(String, Vec<u8>, u32, u32), String> {
    use base64::Engine;
    if is_file_name(src) {
        return Err(format!("image « {src} » non jointe : ajoutez-la avec les images de l'import, ou collez-la ensuite dans la page (Ctrl+V)"));
    }
    let b64 = src.split_once("base64,").map(|(_, b)| b).unwrap_or(src);
    let clean: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
    let data = base64::engine::general_purpose::STANDARD.decode(clean).map_err(|e| format!("base64 invalide : {e}"))?;
    let fmt = image::guess_format(&data).map_err(|e| format!("format inconnu : {e}"))?;
    let mime = match fmt { image::ImageFormat::Jpeg => "image/jpeg", image::ImageFormat::Png => "image/png", _ => return Err("seuls PNG et JPEG sont acceptés".into()) };
    // Les dimensions suffisent : décoder toute l'image ralentirait beaucoup un import illustré
    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(&data), fmt).into_dimensions().map_err(|e| format!("image illisible : {e}"))?;
    Ok((mime.into(), data, w, h))
}

fn resolve_parent(c: &Connection, space: i64, parent: &str) -> rusqlite::Result<Option<i64>> {
    if parent.is_empty() {
        return Ok(None);
    }
    match parent.split_once(':') {
        Some((k, code)) if normalize_kind(k).is_some() => c
            .query_row("SELECT id FROM pages WHERE is_template=0 AND kind=?1 AND code=?2 COLLATE NOCASE ORDER BY space_id IS ?3 DESC, id", params![normalize_kind(k).unwrap(), code.trim(), space], |r| r.get(0))
            .optional(),
        _ => c.query_row("SELECT id FROM pages WHERE is_template=0 AND space_id=?1 AND title=?2 COLLATE NOCASE ORDER BY kind='dossier' DESC, id", params![space, parent], |r| r.get(0)).optional(),
    }
}

/// Page existante à mettre à jour. Règle de sécurité : une page n'est mise à jour que si c'est
/// **la même** page : même type + même code + même titre (ou, sans code, même titre sous le même
/// parent). Un code partagé (onglets d'un écran, ex. wdpram01) ne suffit jamais à écraser une
/// autre page. Pour renommer une page par import, le fichier doit le dire : "replaces": "Titre actuel".
fn find_existing(c: &Connection, space: i64, kind: &str, code: &str, title: &str, parent: &str, replaces: &str) -> rusqlite::Result<Option<i64>> {
    let wanted = if replaces.is_empty() { title } else { replaces };
    if !code.is_empty() {
        return c
            .query_row("SELECT id FROM pages WHERE is_template=0 AND kind=?1 AND code=?2 COLLATE NOCASE AND title=?3 COLLATE NOCASE ORDER BY space_id IS ?4 DESC, id", params![kind, code, wanted, space], |r| r.get(0))
            .optional();
    }
    match resolve_parent(c, space, parent)? {
        // Parent demandé mais pas encore créé : la page est forcément nouvelle
        None if !parent.is_empty() => Ok(None),
        Some(p) => c.query_row("SELECT id FROM pages WHERE is_template=0 AND space_id=?1 AND title=?2 COLLATE NOCASE AND parent_id=?3", params![space, wanted, p], |r| r.get(0)).optional(),
        None => c.query_row("SELECT id FROM pages WHERE is_template=0 AND space_id=?1 AND title=?2 COLLATE NOCASE AND kind=?3 ORDER BY parent_id IS NULL DESC, id", params![space, wanted, kind], |r| r.get(0)).optional(),
    }
}

pub fn run_import(c: &Connection, data: &Value, dry_run: bool, space_id: Option<i64>, author: &str) -> R<Value> {
    let pages = data.get("pages").and_then(Value::as_array).ok_or_else(|| bad("Clé \"pages\" manquante ou invalide"))?;
    let mut warnings: Vec<String> = vec![];
    let mut actions: Vec<Value> = vec![];
    let tx = c.unchecked_transaction()?; // annulée si elle n'est pas validée à la fin
    {
        let space = match space_id {
            Some(id) => id,
            None => {
                let name = if st(data, "space").is_empty() { "SilverCS" } else { st(data, "space") };
                match c.query_row("SELECT id FROM spaces WHERE name=?1 COLLATE NOCASE", [name], |r| r.get(0)).optional()? {
                    Some(id) => id,
                    None => {
                        c.execute("INSERT INTO spaces(name, position) VALUES (?1, (SELECT COALESCE(MAX(position),0)+1 FROM spaces))", [name])?;
                        actions.push(json!({"action": "création espace", "title": name}));
                        c.last_insert_rowid()
                    }
                }
            }
        };
        let mut created: Vec<(i64, String)> = vec![];
        let mut new_pages = std::collections::HashSet::new();
        for (i, p) in pages.iter().enumerate() {
            let title = st(p, "title");
            if title.is_empty() {
                warnings.push(format!("Page n°{} sans titre : ignorée", i + 1));
                continue;
            }
            let kind = match normalize_kind(st(p, "type")) {
                Some(k) => k,
                None => {
                    warnings.push(format!("« {title} » : type « {} » inconnu, page libre utilisée", st(p, "type")));
                    "libre"
                }
            };
            let code = st(p, "code");
            let existing = find_existing(c, space, kind, code, title, st(p, "parent"), st(p, "replaces"))?
                // Deux pages de même titre dans le fichier : deux pages, la seconde n'écrase pas la première
                .filter(|id| kind == "dossier" || !new_pages.contains(id));
            if existing.is_none() && !code.is_empty() {
                let same: Vec<String> = c
                    .prepare("SELECT title FROM pages WHERE is_template=0 AND kind=?1 AND code=?2 COLLATE NOCASE")?
                    .query_map(params![kind, code], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                if !same.is_empty() {
                    warnings.push(format!("« {title} » : le code {code} est déjà utilisé par « {} » ; une nouvelle page est créée, aucune page existante n'est modifiée", same.join(" », « ")));
                }
                if !st(p, "replaces").is_empty() {
                    warnings.push(format!("« {title} » : page à remplacer « {} » introuvable ; une nouvelle page est créée", st(p, "replaces")));
                }
            }
            if kind == "dossier" {
                // Un dossier n'a pas de contenu : s'il existe déjà, il est simplement réutilisé
                let id = match existing {
                    Some(id) => id,
                    None => {
                        let id = insert_page(c, &PageIn { title: title.into(), space_id: Some(space), parent_id: None, kind: Some("dossier".into()), code: Some(String::new()), summary: Some(st(p, "summary").into()), content: Some(json!({"blocks": [], "meta": {"deps": [], "tables": []}, "folder": {"color": if st(p, "color").is_empty() { "#1e3a8a" } else { st(p, "color") }, "icon": st(p, "icon")}})), is_template: false, template_id: None, module: None, base_rev: None, author: author.to_string() })?;
                        actions.push(json!({"action": "création", "title": title, "kind": "dossier", "code": ""}));
                        id
                    }
                };
                created.push((id, st(p, "parent").to_string()));
                continue;
            }
            let old_content = match existing {
                Some(id) => page_row(c, id)?.map(|v| v["content"].clone()),
                None => None,
            };
            let has_image = old_content.as_ref().and_then(|o| o["blocks"].as_array()).is_some_and(|b| b.iter().any(|x| x["type"] == "screenshot" && x["image_id"].is_i64()));
            let new_image = match st(p, "screenshot") {
                "" => None,
                _ if has_image => { warnings.push(format!("« {title} » : capture déjà présente, celle du fichier est ignorée")); None }
                src => match decode_image(src) {
                    Ok((mime, data, w, h)) => {
                        c.execute("INSERT INTO images(mime, data, width, height) VALUES (?1, ?2, ?3, ?4)", params![mime, data, w, h])?;
                        Some(c.last_insert_rowid())
                    }
                    Err(e) => { warnings.push(format!("« {title} » : capture ignorée ({e})")); None }
                },
            };
            let mut caps = std::collections::HashMap::new();
            let md = st(p, "markdown");
            let mut no_image = 0;
            for d in p.get("screenshots").and_then(Value::as_array).into_iter().flatten() {
                let (cid, src) = (st(d, "id"), st(d, "image"));
                if !cid.is_empty() && !md.contains(&format!("[[capture:{cid}]]")) && !md.contains(&format!("[[capture:{cid}|")) {
                    warnings.push(format!("« {title} » : la capture « {cid} » n'est placée nulle part dans le texte (ligne [[capture:{cid}]] manquante) : ignorée"));
                    continue;
                }
                if !cid.is_empty() && src.is_empty() { no_image += 1; }
                if cid.is_empty() || src.is_empty() { continue; }
                match decode_image(src) {
                    Ok((mime, data, w, h)) => {
                        c.execute("INSERT INTO images(mime, data, width, height) VALUES (?1, ?2, ?3, ?4)", params![mime, data, w, h])?;
                        caps.insert(cid.to_string(), c.last_insert_rowid());
                    }
                    Err(e) => warnings.push(format!("« {title} » : capture « {cid} » sans image ({e})")),
                }
            }
            if no_image > 0 {
                warnings.push(format!("« {title} » : {no_image} capture(s) sans image, à coller ensuite dans la page (bloc « Capture » vide, Ctrl+V)"));
            }
            let mut content = build_content(p, i, old_content.as_ref(), new_image, &caps);
            note_import(&mut content);
            let (kept, lost) = old_content.as_ref().map(|o| keep_manual(o, &mut content)).unwrap_or((0, 0));
            if lost > 0 { warnings.push(format!("« {title} » : {lost} bloc(s) modifié(s) à la main ont aussi changé dans le fichier, la version du fichier est prise (la vôtre reste dans l'historique de la page)")); }
            // Résumé ou module absent du fichier : celui saisi dans SilverDoc est gardé
            let given = |k: &str| Some(st(p, k).to_string()).filter(|v| !v.is_empty());
            let input = PageIn {
                title: title.into(),
                space_id: Some(space),
                parent_id: None,
                kind: Some(kind.into()),
                code: Some(code.into()),
                summary: given("summary"),
                content: Some(content),
                is_template: false,
                template_id: None,
                module: given("module"),
                base_rev: None,
                author: author.to_string(),
            };
            let id = match existing {
                Some(id) => {
                    let old_title: String = c.query_row("SELECT title FROM pages WHERE id=?1", [id], |r| r.get(0))?;
                    write_page(c, id, &input)?;
                    actions.push(json!({"action": "mise à jour", "title": title, "old_title": old_title, "page_id": id, "kind": kind, "code": code, "kept": kept}));
                    id
                }
                None => {
                    let id = insert_page(c, &input)?;
                    new_pages.insert(id);
                    actions.push(json!({"action": "création", "title": title, "kind": kind, "code": code}));
                    id
                }
            };
            if let Some(f) = p.get("fiche").filter(|f| f.is_object()) {
                crate::doc::merge_doc(c, id, f)?;
            }
            created.push((id, st(p, "parent").to_string()));
        }
        // Rattachement aux pages parentes (une fois toutes les pages créées)
        for (id, parent) in created {
            if parent.is_empty() {
                continue;
            }
            let mut pid = resolve_parent(c, space, &parent)?;
            if pid.is_none() && !parent.contains(':') {
                // Parent inconnu : un dossier de rangement à ce nom est créé (jamais une page)
                let fid = insert_page(c, &PageIn { title: parent.clone(), space_id: Some(space), parent_id: None, kind: Some("dossier".into()), code: Some(String::new()), summary: None, content: None, is_template: false, template_id: None, module: None, base_rev: None, author: author.to_string() })?;
                actions.push(json!({"action": "création", "title": parent, "kind": "dossier", "code": ""}));
                pid = Some(fid);
            }
            match pid {
                Some(pid) if pid != id => {
                    let pos: i64 = c.query_row("SELECT COALESCE(MAX(position),0)+1 FROM pages WHERE parent_id=?1", [pid], |r| r.get(0))?;
                    c.execute("UPDATE pages SET parent_id=?1, position=?3 WHERE id=?2 AND parent_id IS NOT ?1", params![pid, id, pos])?;
                }
                _ => warnings.push(format!("Page parente « {parent} » introuvable : page laissée à la racine")),
            }
        }
    }
    if dry_run { tx.rollback()?; } else { tx.commit()?; }
    Ok(json!({"dry_run": dry_run, "actions": actions, "warnings": warnings}))
}

async fn import(State(s): State<AppState>, Query(q): Query<Q>, headers: axum::http::HeaderMap, body: String) -> R<Json<Value>> {
    let data: Value = serde_json::from_str(body.trim_start_matches('\u{feff}')).map_err(|e| bad(format!("JSON invalide : {e}")))?;
    let c = s.db.lock().unwrap();
    // Sauvegarde complète de la base avant tout import réel : on peut toujours revenir en arrière
    let backup = if q.dry_run {
        String::new()
    } else {
        let path: String = c.query_row("SELECT file FROM pragma_database_list WHERE name='main'", [], |r| r.get(0))?;
        if path.is_empty() { String::new() } else { crate::db::backup(&c, &path, "avant-import").map_err(|e| bad(format!("Sauvegarde avant import impossible, rien n'a été importé : {e}")))? }
    };
    let mut r = run_import(&c, &data, q.dry_run, q.space_id, &format!("{} (import)", user_of(&headers)).trim_start().to_string())?;
    r["backup"] = json!(backup);
    Ok(Json(r))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_keeps_zones() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        crate::db::seed(&c).unwrap();
        let data: Value = serde_json::from_str(include_str!("../docs/exemple-pages.json")).unwrap();
        let r = run_import(&c, &data, false, None, "test").unwrap();
        assert!(r["warnings"].as_array().unwrap().is_empty(), "{r}");
        // L'utilisateur dessine une zone sur la capture du champ "Code client"
        let id: i64 = c.query_row("SELECT id FROM pages WHERE kind='menu' AND code='VTE010'", [], |r| r.get(0)).unwrap();
        let mut p = page_row(&c, id).unwrap().unwrap();
        for b in p["content"]["blocks"].as_array_mut().unwrap() {
            if b["type"] == "screenshot" { b["image_id"] = json!(42); b["zones"] = json!([{"id":"z1","n":1,"x":0.1,"y":0.1,"w":0.2,"h":0.05}]); }
            if b["name"] == "Code client" { b["zone"] = json!("z1"); }
        }
        c.execute("UPDATE pages SET content=?1 WHERE id=?2", params![p["content"].to_string(), id]).unwrap();
        // Ré-import : la zone et l'image doivent être conservées
        let r2 = run_import(&c, &data, false, None, "test").unwrap();
        assert!(r2["actions"].as_array().unwrap().iter().all(|a| a["action"] == "mise à jour"), "{r2}");
        let p = page_row(&c, id).unwrap().unwrap();
        let blocks = p["content"]["blocks"].as_array().unwrap();
        assert!(blocks.iter().any(|b| b["type"] == "screenshot" && b["image_id"] == 42));
        assert!(blocks.iter().any(|b| b["name"] == "Code client" && b["zone"] == "z1"));
        let parent: Option<i64> = c.query_row("SELECT parent_id FROM pages WHERE id=?1", [id], |r| r.get(0)).unwrap();
        assert!(parent.is_some());
    }

    #[test]
    fn blocks_added_by_hand_survive_a_new_import() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        crate::db::seed(&c).unwrap();
        let file = |md: &str| json!({"format": "silverdoc-pages/1", "pages": [{"type": "prog", "code": "P1", "title": "P", "markdown": md, "uses": {"ve": ["SOC"]}}]});
        run_import(&c, &file("## Rôle\n\nTexte A\n\n## Règles\n\nTexte B\n\nTexte C"), false, None, "test").unwrap();
        let id: i64 = c.query_row("SELECT id FROM pages WHERE code='P1'", [], |r| r.get(0)).unwrap();
        let get = || page_row(&c, id).unwrap().unwrap()["content"].clone();
        let texts = |v: &Value| v["blocks"].as_array().unwrap().iter().map(|b| b["text"].as_str().unwrap_or("?").to_string()).collect::<Vec<_>>();
        let mut p = get();
        assert_eq!(texts(&p), ["Rôle", "Texte A", "Règles", "Texte B", "Texte C"]);
        let b = p["blocks"].as_array_mut().unwrap();
        b[3]["text"] = json!("Texte B corrigé");
        b.push(json!({"id": "u3", "type": "heading", "text": "Ma section"}));
        b.push(json!({"id": "u4", "type": "screenshot", "image_id": 7, "zones": []}));
        b.push(json!({"id": "u5", "type": "text", "text": ""}));
        b.insert(2, json!({"id": "u1", "type": "text", "text": "Remarque"}));
        b.insert(0, json!({"id": "u0", "type": "callout", "text": "Attention"}));
        p["meta"]["deps"].as_array_mut().unwrap().push(json!({"kind": "ve", "code": "DEPOT", "note": ""}));
        let save = |v: &Value| c.execute("UPDATE pages SET content=?1 WHERE id=?2", params![v.to_string(), id]).unwrap();
        save(&p);
        // Le fichier a changé « Texte A » et ajouté un paragraphe ; il n'a pas touché à « Texte B »
        let r = run_import(&c, &file("## Rôle\n\nTexte A2\n\n## Règles\n\nTexte B\n\nTexte C\n\nTexte D"), false, None, "test").unwrap();
        let p = get();
        assert_eq!(texts(&p), ["Attention", "Rôle", "Texte A2", "Remarque", "Règles", "Texte B corrigé", "Texte C", "Ma section", "?", "Texte D"]);
        assert_eq!((p["meta"]["deps"].as_array().unwrap().len(), r["actions"][0]["kept"].as_i64()), (2, Some(6)));
        // Encore une fois : rien n'est doublé ni perdu
        let r = run_import(&c, &file("## Rôle\n\nTexte A2\n\n## Règles\n\nTexte B3\n\nTexte C"), false, None, "test").unwrap();
        assert_eq!(texts(&get()), ["Attention", "Rôle", "Texte A2", "Remarque", "Règles", "Texte B3", "Texte C", "Ma section", "?"]);
        assert!(r["warnings"][0].as_str().unwrap().contains("modifié"), "{r}");
        // Page importée par une ancienne version : les ajouts sont reconnus à leur identifiant
        let mut p = get();
        p["meta"].as_object_mut().unwrap().remove("import");
        save(&p);
        run_import(&c, &file("## Rôle\n\nNouveau"), false, None, "test").unwrap();
        assert_eq!(texts(&get()), ["Attention", "Rôle", "Nouveau", "Remarque", "Ma section", "?"]);
    }

    #[test]
    fn same_titles_in_a_file_stay_two_pages() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        crate::db::seed(&c).unwrap();
        let data = json!({"format": "silverdoc-pages/1", "pages": [
            {"type": "libre", "title": "Contrôles", "markdown": "premier"}, {"type": "libre", "title": "Contrôles", "markdown": "second"}]});
        run_import(&c, &data, false, None, "test").unwrap();
        let text: Vec<String> = c.prepare("SELECT content FROM pages WHERE title='Contrôles' ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
        assert_eq!(text.len(), 2);
        assert!(text[0].contains("premier") && text[1].contains("second"));
    }

    #[test]
    fn procedure_with_several_captures_in_text() {
        use base64::Engine;
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        crate::db::seed(&c).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(4, 4).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner()));
        let md = "## Accès\n\n[[capture:menu]]\n\nCliquer [[zone:1]].\n\n[[capture:ecran|Écran]]\n\nCocher [[zone:2]].";
        let data = json!({"format": "silverdoc-pages/1", "pages": [{"title": "MOP", "type": "procedure", "code": "MOP1", "markdown": md,
            "screenshots": [{"id": "menu", "image": url, "caption": "Menu", "zones": [{"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2, "label": "Tuile"}]},
                            {"id": "ecran", "image": url, "zones": [{"x": 0.1, "y": 0.1, "w": 0.1, "h": 0.1}, {"x": 0.5, "y": 0.5, "w": 0.1, "h": 0.1}]}]}]});
        run_import(&c, &data, false, None, "test").unwrap();
        let id: i64 = c.query_row("SELECT id FROM pages WHERE code='MOP1'", [], |r| r.get(0)).unwrap();
        let blocks = page_row(&c, id).unwrap().unwrap()["content"]["blocks"].as_array().unwrap().clone();
        let shots: Vec<&Value> = blocks.iter().filter(|b| b["type"] == "screenshot").collect();
        assert_eq!(shots.len(), 2);
        assert_eq!(shots[0]["id"], "cap_menu");
        assert_eq!(shots[0]["caption"], "Menu");
        assert_eq!(shots[0]["zones"][0]["label"], "Tuile");
        assert_eq!(shots[1]["caption"], "Écran");
        assert_eq!(shots[1]["zones"][1]["id"], "z2");
        assert!(shots.iter().all(|s| s["image_id"].is_i64()));
        // Les captures restent dans le fil du texte (pas de section « Écran et champs »)
        assert!(!blocks.iter().any(|b| b["text"] == "Écran et champs"));
        let pos = |t: &str| blocks.iter().position(|b| b["text"].as_str().is_some_and(|x| x.contains(t))).unwrap();
        let pos_id = |i: &str| blocks.iter().position(|b| b["id"] == i).unwrap();
        assert!(pos_id("cap_menu") < pos("Cliquer") && pos("Cliquer") < pos_id("cap_ecran") && pos_id("cap_ecran") < pos("Cocher"));
        // Ré-import sans images : celles déjà posées sont gardées, sans doublon
        let mut d2 = data.clone();
        d2["pages"][0]["screenshots"] = json!([]);
        run_import(&c, &d2, false, None, "test").unwrap();
        let blocks = page_row(&c, id).unwrap().unwrap()["content"]["blocks"].as_array().unwrap().clone();
        let shots: Vec<&Value> = blocks.iter().filter(|b| b["type"] == "screenshot").collect();
        assert_eq!(shots.len(), 2);
        assert!(shots.iter().all(|s| s["image_id"].is_i64()));
    }

    #[test]
    fn import_screenshot_with_zones() {
        use base64::Engine;
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        crate::db::seed(&c).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(4, 4).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner()));
        let data = json!({"format": "silverdoc-pages/1", "pages": [{"title": "Écran test", "type": "menu", "code": "T01", "markdown": "x", "screenshot": url,
            "fields": [{"name": "A", "description": "a", "zone": {"x": 0.1, "y": 0.2, "w": 0.3, "h": 0.1}}, {"name": "B", "description": "b"}]}]});
        run_import(&c, &data, false, None, "test").unwrap();
        let id: i64 = c.query_row("SELECT id FROM pages WHERE code='T01'", [], |r| r.get(0)).unwrap();
        let content = page_row(&c, id).unwrap().unwrap()["content"].clone();
        let blocks = content["blocks"].as_array().unwrap();
        let shot = blocks.iter().find(|b| b["type"] == "screenshot").unwrap();
        assert!(shot["image_id"].is_i64());
        assert_eq!(shot["zones"].as_array().unwrap().len(), 1);
        let fa = blocks.iter().find(|b| b["type"] == "field" && b["name"] == "A").unwrap();
        assert_eq!(fa["zone"], shot["zones"][0]["id"]);
        // Ré-import : la capture existante est gardée, pas de doublon d'image
        let r = run_import(&c, &data, false, None, "test").unwrap();
        assert_eq!(r["warnings"].as_array().unwrap().len(), 1);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn tabs_sharing_a_code_stay_separate_pages() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        let pg = |title: &str, parent: &str| json!({"title": title, "type": "ecran", "code": "wdpram01", "parent": parent, "markdown": title});
        run_import(&c, &json!({"format": "silverdoc-pages/1", "pages": [pg("Maintenance Produits", ""), pg("Poids & Statut", "Maintenance Produits"), pg("Désignation & Unités", "Maintenance Produits")]}), false, None, "t").unwrap();
        let r = run_import(&c, &json!({"format": "silverdoc-pages/1", "pages": [pg("Description", "Maintenance Produits")]}), false, None, "t").unwrap();
        assert_eq!(r["actions"][0]["action"], "création", "{r}");
        let n: i64 = c.query_row("SELECT COUNT(*) FROM pages WHERE code='wdpram01'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 4);
        // ré-import : mise à jour de la même page
        let r = run_import(&c, &json!({"format": "silverdoc-pages/1", "pages": [pg("Description", "Maintenance Produits")]}), false, None, "t").unwrap();
        assert_eq!(r["actions"][0]["action"], "mise à jour", "{r}");
        // même code, titre différent : jamais d'écrasement, une nouvelle page est créée (avec un avertissement)
        run_import(&c, &json!({"format": "silverdoc-pages/1", "pages": [{"title": "A", "type": "menu", "code": "M1", "markdown": "x"}]}), false, None, "t").unwrap();
        let r = run_import(&c, &json!({"format": "silverdoc-pages/1", "pages": [{"title": "A renommé", "type": "menu", "code": "M1", "markdown": "x"}]}), true, None, "t").unwrap();
        assert_eq!(r["actions"][0]["action"], "création", "{r}");
        assert_eq!(r["warnings"].as_array().unwrap().len(), 1, "{r}");
        // renommage explicite : "replaces"
        let r = run_import(&c, &json!({"format": "silverdoc-pages/1", "pages": [{"title": "A renommé", "replaces": "A", "type": "menu", "code": "M1", "markdown": "x"}]}), false, None, "t").unwrap();
        assert_eq!(r["actions"][0]["action"], "mise à jour", "{r}");
        assert_eq!(r["actions"][0]["old_title"], "A", "{r}");
        // la page parente qui partage le code n'est jamais touchée
        let t: String = c.query_row("SELECT title FROM pages WHERE code='wdpram01' AND parent_id IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(t, "Maintenance Produits");
    }

    #[test]
    fn folders_are_created_and_never_rewritten() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        // parent inconnu : un dossier de rangement est créé
        let r = run_import(&c, &json!({"format": "silverdoc-pages/1", "pages": [{"title": "MOP Articles", "type": "procedure", "parent": "Articles", "markdown": "x"}]}), false, None, "t").unwrap();
        assert_eq!(r["actions"].as_array().unwrap().len(), 3, "{r}");
        let (k, n): (String, i64) = c.query_row("SELECT p.kind, (SELECT COUNT(*) FROM pages x WHERE x.parent_id=p.id) FROM pages p WHERE title='Articles'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((k.as_str(), n), ("dossier", 1));
        // dossier déclaré dans le fichier : réutilisé tel quel, pas de nouvelle révision
        let r = run_import(&c, &json!({"format": "silverdoc-pages/1", "pages": [{"title": "Articles", "type": "dossier"}, {"title": "Autre", "parent": "Articles", "markdown": "y"}]}), false, None, "t").unwrap();
        assert_eq!(r["actions"].as_array().unwrap().len(), 1, "{r}");
        let n: i64 = c.query_row("SELECT COUNT(*) FROM pages WHERE kind='dossier'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn procedure_written_by_copilot_without_images() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        let md = "## Étapes\n\n[[capture:menu]]\n\n1. Cliquer [[zone:1]].\n\n[[capture:ecran|Écran de saisie]]\n\n2. Saisir [[zone:1]].";
        let data = json!({"format": "silverdoc-pages/1", "pages": [{"title": "MOP test", "type": "procedure", "code": "MOPT", "markdown": md,
            "screenshots": [{"id": "menu", "image": "01-menu.png", "zones": [{"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2, "label": "Menu"}]},
                            {"id": "ecran"}, {"id": "oubliee", "image": "03.png"}]}]});
        let r = run_import(&c, &data, false, None, "test").unwrap();
        let w = r["warnings"].to_string();
        assert!(w.contains("01-menu.png") && w.contains("oubliee") && w.contains("sans image"), "{w}");
        let id: i64 = c.query_row("SELECT id FROM pages WHERE code='MOPT'", [], |r| r.get(0)).unwrap();
        let blocks = page_row(&c, id).unwrap().unwrap()["content"]["blocks"].as_array().unwrap().clone();
        let shots: Vec<&Value> = blocks.iter().filter(|b| b["type"] == "screenshot").collect();
        assert_eq!(shots.len(), 2);
        assert!(shots.iter().all(|s| s["image_id"].is_null()));
        assert_eq!(shots[0]["zones"][0]["label"], "Menu");
        assert_eq!(shots[1]["caption"], "Écran de saisie");
    }
}

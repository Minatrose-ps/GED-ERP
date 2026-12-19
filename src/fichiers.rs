//! Espaces projet rangés dans un dossier OneDrive / Teams synchronisé sur le poste.
//!
//! - L'espace projet a un dossier racine (`spaces.meta.root`), en général la bibliothèque
//!   d'une équipe Teams synchronisée par OneDrive.
//! - Chaque dossier SilverDoc a un emplacement sur disque : par défaut le sous-dossier de même
//!   nom dans celui du parent (`content.folder.path` vide), un chemin personnalisé, ou aucun ("-").
//! - Un document de projet est une page `fichier` : un vrai fichier (Word…) dans le dossier de
//!   sa page parente (`content.file.name`). SilverDoc garde la fiche (type, version, statut…),
//!   suit les modifications faites par les autres (date, auteur, texte pour la recherche) et
//!   met à jour le cartouche du .docx à chaque « Nouvelle version ».
use crate::api::{AppState, R, bad, not_found, user_of};
use axum::{Json, Router, extract::{Path, State}, http::HeaderMap, routing::{get, post}};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path as FsPath, PathBuf};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/fs/onedrive", get(onedrive_libraries))
        .route("/api/fs/pick-folder", post(pick_folder))
        .route("/api/fs/open", post(open))
        .route("/api/spaces/{id}/files", get(space_files))
        .route("/api/spaces/{id}/sync-dirs", post(sync_dirs_route))
        .route("/api/spaces/{id}/adopt", post(adopt))
        .route("/api/spaces/{id}/seen", post(seen_all))
        .route("/api/spaces/{id}/ignore", post(ignore))
        .route("/api/files/overview", get(overview))
        .route("/api/files/models", get(models))
        .route("/api/files/new", post(new_document))
        .route("/api/pages/{id}/file", get(file_info))
        .route("/api/pages/{id}/file/seen", post(seen))
        .route("/api/pages/{id}/file/pdf", post(file_pdf))
}

// ---------- Chemins ----------

/// Nom utilisable comme dossier ou fichier Windows.
pub fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    let t = t.trim().trim_end_matches(['.', ' ']).chars().take(120).collect::<String>();
    if t.is_empty() { "Sans titre".into() } else { t }
}

struct Node { parent: Option<i64>, space: i64, kind: String, title: String, content: Value }

fn node(c: &Connection, id: i64) -> Option<Node> {
    c.query_row("SELECT parent_id, COALESCE(space_id,0), kind, title, content FROM pages WHERE id=?1", [id], |r| {
        Ok(Node { parent: r.get(0)?, space: r.get(1)?, kind: r.get(2)?, title: r.get(3)?, content: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(json!({})) })
    }).ok()
}

/// Dossier racine du projet, s'il est défini.
pub fn space_root(c: &Connection, space: i64) -> Option<PathBuf> {
    let m = crate::doc::space_meta(c, space);
    m["root"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Dossier sur disque où vont les éléments rangés sous `parent` (une page ou la racine).
fn container_dir(c: &Connection, parent: Option<i64>, space: i64, depth: usize) -> Option<PathBuf> {
    if depth > 40 { return None; }
    match parent {
        None => space_root(c, space),
        Some(id) => {
            let n = node(c, id)?;
            if n.kind == "dossier" { folder_dir_n(c, &n, depth + 1) } else { container_dir(c, n.parent, n.space, depth + 1) }
        }
    }
}

fn folder_dir_n(c: &Connection, n: &Node, depth: usize) -> Option<PathBuf> {
    let setting = n.content["folder"]["path"].as_str().unwrap_or("").trim().to_string();
    if setting == "-" { return None; }
    if !setting.is_empty() && FsPath::new(&setting).is_absolute() { return Some(PathBuf::from(setting)); }
    let parent = container_dir(c, n.parent, n.space, depth + 1)?;
    Some(parent.join(if setting.is_empty() { safe_name(&n.title) } else { setting }))
}

/// Dossier sur disque d'une page « dossier ».
pub fn folder_dir(c: &Connection, id: i64) -> Option<PathBuf> {
    let n = node(c, id)?;
    if n.kind != "dossier" { return None; }
    folder_dir_n(c, &n, 0)
}

/// Fichier d'une page « fichier ».
pub fn file_path(c: &Connection, id: i64) -> Option<PathBuf> {
    let n = node(c, id)?;
    if n.kind != "fichier" { return None; }
    file_path_n(c, &n)
}

fn file_path_n(c: &Connection, n: &Node) -> Option<PathBuf> {
    let name = n.content["file"]["name"].as_str().map(str::trim).filter(|s| !s.is_empty())?;
    Some(container_dir(c, n.parent, n.space, 0)?.join(name))
}

/// Dossier où ranger l'export d'une page (dossier : le sien ; page : celui de son parent) ou d'un espace.
pub fn export_dir(c: &Connection, page: Option<i64>, space: Option<i64>) -> Option<PathBuf> {
    match (page, space) {
        (Some(id), _) => {
            let n = node(c, id)?;
            if n.kind == "dossier" { folder_dir_n(c, &n, 0) } else { container_dir(c, n.parent, n.space, 0) }
        }
        (None, Some(s)) => space_root(c, s),
        _ => None,
    }
}

fn mtime(p: &FsPath) -> i64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Fichiers temporaires et dossiers techniques ignorés.
fn ignored(name: &str) -> bool {
    let l = name.to_lowercase();
    name.starts_with("~$") || name.starts_with('.') || name.starts_with('~') || l == "desktop.ini" || l == "thumbs.db" || l == "_versions" || l == "forms" || l.ends_with(".tmp")
}

/// Crée (si besoin) le dossier disque d'une page dossier. Erreur lisible si la racine du projet est absente.
pub fn ensure_dir(c: &Connection, id: i64) -> Result<Option<PathBuf>, String> {
    let Some(n) = node(c, id) else { return Ok(None) };
    let Some(root) = space_root(c, n.space) else { return Ok(None) };
    let Some(d) = folder_dir_n(c, &n, 0) else { return Ok(None) };
    if !root.is_dir() { return Err(format!("Dossier du projet introuvable : {} (OneDrive est-il démarré ?)", root.display())); }
    std::fs::create_dir_all(&d).map_err(|e| format!("Création du dossier {} impossible : {e}", d.display()))?;
    Ok(Some(d))
}

/// Crée tous les dossiers manquants d'un espace projet. Renvoie le nombre de dossiers créés.
pub fn sync_dirs(c: &Connection, space: i64) -> Result<usize, String> {
    let Some(root) = space_root(c, space) else { return Ok(0) };
    if !root.is_dir() { return Err(format!("Dossier du projet introuvable : {}", root.display())); }
    let ids: Vec<i64> = c.prepare("SELECT id FROM pages WHERE space_id=?1 AND kind='dossier' AND is_template=0").and_then(|mut st| st.query_map([space], |r| r.get(0))?.collect()).map_err(|e| e.to_string())?;
    let mut n = 0;
    for id in ids {
        if let Some(d) = folder_dir(c, id) {
            if !d.exists() {
                std::fs::create_dir_all(&d).map_err(|e| format!("Création du dossier {} impossible : {e}", d.display()))?;
                n += 1;
            }
        }
    }
    Ok(n)
}

/// État disque d'une page avant modification (pour suivre un renommage ou un déplacement).
pub struct Before { kind: String, path: Option<PathBuf>, setting: String }

pub fn before_change(c: &Connection, id: i64) -> Option<Before> {
    let n = node(c, id)?;
    match n.kind.as_str() {
        "dossier" => Some(Before { path: folder_dir_n(c, &n, 0), setting: n.content["folder"]["path"].as_str().unwrap_or("").to_string(), kind: n.kind }),
        "fichier" => Some(Before { path: file_path_n(c, &n), setting: String::new(), kind: n.kind }),
        _ => None,
    }
}

/// Après un renommage, un déplacement ou un changement d'emplacement : le dossier (ou le fichier)
/// suit sur le disque. Rien n'est jamais supprimé. Renvoie un message à afficher si besoin.
pub fn after_change(c: &Connection, id: i64, before: Option<Before>) -> Option<String> {
    let b = before?;
    let n = node(c, id)?;
    space_root(c, n.space).filter(|r| r.is_dir())?;
    if b.kind == "dossier" && n.kind == "dossier" {
        let new = folder_dir_n(c, &n, 0)?;
        let setting = n.content["folder"]["path"].as_str().unwrap_or("").to_string();
        if b.path.as_ref() == Some(&new) { if !new.exists() { let _ = std::fs::create_dir_all(&new); } return None; }
        match b.path {
            // Renommé ou déplacé dans SilverDoc : le dossier est renommé / déplacé sur le disque
            Some(old) if setting == b.setting && old.is_dir() && !new.exists() => {
                if let Some(p) = new.parent() { let _ = std::fs::create_dir_all(p); }
                if let Err(e) = std::fs::rename(&old, &new) {
                    return Some(format!("Le dossier {} n'a pas pu être renommé sur OneDrive ({e}). Un fichier est peut-être ouvert.", old.display()));
                }
                None
            }
            _ => std::fs::create_dir_all(&new).err().map(|e| format!("Création du dossier {} impossible : {e}", new.display())),
        }
    } else if b.kind == "fichier" {
        let (Some(old), Some(new)) = (b.path, file_path_n(c, &n)) else { return None };
        if old == new || !old.is_file() || new.exists() { return None; }
        if let Some(who) = locked_by(&old) { return Some(format!("« {} » est ouvert par {who} : le fichier reste à son ancien emplacement.", n.title)); }
        if let Some(p) = new.parent() { let _ = std::fs::create_dir_all(p); }
        std::fs::rename(&old, &new).err().map(|e| format!("Déplacement du fichier impossible : {e}"))
    } else {
        None
    }
}

// ---------- Fichiers Word ----------

/// Le fichier est-il ouvert dans Word / Excel sur un poste synchronisé ? (fichier verrou « ~$… »)
pub fn locked_by(file: &FsPath) -> Option<String> {
    let name = file.file_name()?.to_string_lossy().to_string();
    let dir = file.parent()?;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let Some(rest) = n.strip_prefix("~$") else { continue };
        // Word nomme le verrou « ~$ » + le nom, en retirant 1 ou 2 caractères au début des noms longs
        let (rn, nn) = (rest.chars().count(), name.chars().count());
        if !rest.is_empty() && (rest == name || ((rn + 2 == nn || rn + 1 == nn) && name.ends_with(rest))) {
            let bytes = std::fs::read(e.path()).unwrap_or_default();
            let len = *bytes.first().unwrap_or(&0) as usize;
            let who = bytes.get(1..1 + len).map(|b| String::from_utf8_lossy(b).trim().to_string()).filter(|s| !s.is_empty());
            return Some(who.unwrap_or_else(|| "un autre utilisateur".into()));
        }
    }
    None
}

fn read_zip_entry(data: &[u8], name: &str) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).ok()?;
    let mut f = z.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

pub fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let i = xml.find(&open)?;
    let gt = i + xml[i..].find('>')?;
    if xml[..gt].ends_with('/') { return None; }
    let end = gt + xml[gt..].find(&format!("</{tag}>"))?;
    Some(xml_unescape(&xml[gt + 1..end]).trim().to_string())
}

/// Texte brut du corps d'un .docx (un paragraphe par ligne).
pub fn docx_text(data: &[u8]) -> String {
    let Some(xml) = read_zip_entry(data, "word/document.xml") else { return String::new() };
    let xml = xml.replace("</w:p>", "\n").replace("<w:tab/>", " ").replace("<w:br/>", "\n");
    let mut out = String::with_capacity(xml.len() / 4);
    let mut in_tag = false;
    for ch in xml.chars() {
        match ch { '<' => in_tag = true, '>' => in_tag = false, _ if !in_tag => out.push(ch), _ => {} }
    }
    let t = xml_unescape(&out);
    let lines: Vec<&str> = t.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines.join("\n").chars().take(100_000).collect()
}

/// Dernier auteur enregistré par Word (docProps/core.xml).
fn docx_last_author(data: &[u8]) -> String {
    read_zip_entry(data, "docProps/core.xml").and_then(|x| tag_text(&x, "cp:lastModifiedBy")).filter(|a| a != "unknown").unwrap_or_default()
}

/// Remplace le résultat affiché des champs DOCPROPERTY `name` (champs complexes et simples).
fn patch_fields(xml: &str, name: &str, value: &str) -> String {
    let needle = format!("DOCPROPERTY {name}");
    let mut out = String::with_capacity(xml.len() + 64);
    let mut rest = xml;
    loop {
        let Some(i) = rest.find(&needle) else { out.push_str(rest); break };
        // Le nom doit être complet (SD_Version ≠ SD_VersionV)
        let after = rest[i + needle.len()..].chars().next().unwrap_or(' ');
        if after.is_alphanumeric() || after == '_' {
            out.push_str(&rest[..i + needle.len()]);
            rest = &rest[i + needle.len()..];
            continue;
        }
        // Champ simple <w:fldSimple w:instr="..."> … </w:fldSimple>, sinon champ complexe : separate … end
        let simple_start = rest[..i].rfind("<w:fldSimple").filter(|s| !rest[*s..i].contains('>'));
        let (seg_start, seg_end) = if simple_start.is_some() {
            let s = i + rest[i..].find('>').map(|x| x + 1).unwrap_or(0);
            (s, s + rest[s..].find("</w:fldSimple>").unwrap_or(0))
        } else {
            let Some(sep) = rest[i..].find("w:fldCharType=\"separate\"").map(|x| i + x) else { out.push_str(rest); break };
            let s = sep + rest[sep..].find('>').map(|x| x + 1).unwrap_or(0);
            (s, s + rest[s..].find("w:fldCharType=\"end\"").unwrap_or(0))
        };
        out.push_str(&rest[..seg_start]);
        out.push_str(&set_texts(&rest[seg_start..seg_end], &[value]));
        rest = &rest[seg_end..];
    }
    out
}

/// Met `values[0]` dans le premier <w:t> du fragment, `values[1]` dans le suivant… et vide les autres.
fn set_texts(seg: &str, values: &[&str]) -> String {
    let mut out = String::with_capacity(seg.len());
    let mut rest = seg;
    let mut n = 0;
    loop {
        // <w:t> ou <w:t xml:space="preserve"> (et pas <w:tbl>, <w:tc>…)
        let pos = [rest.find("<w:t>"), rest.find("<w:t ")].into_iter().flatten().min();
        let Some(i) = pos else { out.push_str(rest); break };
        let Some(gt) = rest[i..].find('>').map(|x| i + x) else { out.push_str(rest); break };
        if rest[..gt].ends_with('/') { out.push_str(&rest[..=gt]); rest = &rest[gt + 1..]; continue; }
        let Some(end) = rest[gt..].find("</w:t>").map(|x| gt + x) else { out.push_str(rest); break };
        out.push_str(&rest[..i]);
        out.push_str("<w:t xml:space=\"preserve\">");
        out.push_str(&xml_escape(values.get(n).copied().unwrap_or("")));
        out.push_str("</w:t>");
        n += 1;
        rest = &rest[end + 6..];
    }
    out
}

/// Ajoute une ligne au tableau « Historique des modifications » (repéré par l'en-tête « Pages modifiées »).
fn add_history_row(xml: &str, cells: &[&str; 5]) -> Option<String> {
    let mark = xml.find("Pages modifi")?;
    let tbl_start = xml[..mark].rfind("<w:tbl>")?;
    let tbl_end = mark + xml[mark..].find("</w:tbl>")?;
    let table = &xml[tbl_start..tbl_end];
    let last_tr = [table.rfind("<w:tr>"), table.rfind("<w:tr ")].into_iter().flatten().max()?;
    let tr_end = last_tr + table[last_tr..].find("</w:tr>")? + 7;
    let row = &table[last_tr..tr_end];
    // Une cellule après l'autre : chaque cellule reçoit sa valeur
    let mut new_row = String::new();
    let mut rest = row;
    let mut k = 0;
    while let Some(i) = rest.find("<w:tc>").or_else(|| rest.find("<w:tc ")) {
        let Some(e) = rest[i..].find("</w:tc>").map(|x| i + x + 7) else { break };
        new_row.push_str(&rest[..i]);
        let v = if k == 1 { format!("\u{a0}\u{a0}{}\u{a0}\u{a0}", cells[1]) } else { cells.get(k).copied().unwrap_or("").to_string() };
        new_row.push_str(&set_texts(&rest[i..e], &[&v]));
        k += 1;
        rest = &rest[e..];
    }
    new_row.push_str(rest);
    // Lignes alternées : blanc / gris clair
    let new_row = if new_row.contains("F1F5F9") { new_row.replace("F1F5F9", "FFFFFF") } else { new_row.replace("w:fill=\"FFFFFF\"", "w:fill=\"F1F5F9\"") };
    let at = tbl_start + tr_end;
    Some(format!("{}{}{}", &xml[..at], new_row, &xml[at..]))
}

fn set_custom_props(xml: &str, props: &[(&str, String)]) -> String {
    let mut x = xml.to_string();
    for (name, value) in props {
        let key = format!("name=\"{name}\"");
        let Some(i) = x.find(&key) else { continue };
        let Some(open) = x[i..].find("<vt:lpwstr>").map(|o| i + o + 11) else { continue };
        let Some(close) = x[open..].find("</vt:lpwstr>").map(|o| open + o) else { continue };
        x = format!("{}{}{}", &x[..open], xml_escape(value), &x[close..]);
    }
    x
}

/// Met à jour le cartouche d'un .docx créé par SilverDoc : propriétés, champs affichés, historique.
pub fn patch_docx(data: &[u8], props: &[(&str, String)], history: Option<[&str; 5]>) -> anyhow::Result<Vec<u8>> {
    rewrite_docx(data, |name, mut xml| {
        if name == "docProps/custom.xml" { return Some(set_custom_props(&xml, props)); }
        if name.starts_with("word/") && (name.contains("document") || name.contains("header") || name.contains("footer")) {
            for (n, v) in props { xml = patch_fields(&xml, n, v); }
            if name == "word/document.xml" {
                if let Some(h) = history { if let Some(x) = add_history_row(&xml, &h) { xml = x; } }
            }
            return Some(xml);
        }
        None
    })
}

/// Auteur du document dans ses propriétés Word (créateur et dernier auteur).
pub fn set_core_author(data: &[u8], author: &str) -> anyhow::Result<Vec<u8>> {
    let a = xml_escape(if author.trim().is_empty() { "SilverDoc" } else { author.trim() });
    rewrite_docx(data, |name, xml| (name == "docProps/core.xml").then(|| xml.replace("<dc:creator>unknown</dc:creator>", &format!("<dc:creator>{a}</dc:creator>")).replace("<cp:lastModifiedBy>unknown</cp:lastModifiedBy>", &format!("<cp:lastModifiedBy>{a}</cp:lastModifiedBy>"))))
}

/// Réécrit les parties XML d'un .docx (`edit` renvoie le nouveau XML, ou None pour garder la partie).
pub fn rewrite_docx(data: &[u8], edit: impl Fn(&str, String) -> Option<String>) -> anyhow::Result<Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data))?;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        let o: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let name = f.name()?.to_string();
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes)?;
            if f.is_dir() { w.add_directory(name, o)?; continue; }
            if name.ends_with(".xml") {
                if let Ok(xml) = String::from_utf8(bytes.clone()) {
                    if let Some(x) = edit(&name, xml) { bytes = x.into_bytes(); }
                }
            }
            w.start_file(name, o)?;
            w.write_all(&bytes)?;
        }
        w.finish()?;
    }
    Ok(buf.into_inner())
}

/// Valeurs du cartouche reprises dans les propriétés du document Word.
pub fn doc_props(d: &Value) -> Vec<(&'static str, String)> {
    let s = |k: &str| { let v = d[k].as_str().unwrap_or("").trim().to_string(); if v.is_empty() { "—".to_string() } else { v } };
    vec![
        ("SD_Version", s("version")),
        ("SD_VersionV", format!("V{}", d["version"].as_str().unwrap_or("1.0"))),
        ("SD_Updated", s("updated")),
        ("SD_LastAuthor", s("last_author")),
        ("SD_Valideur", s("valideur")),
        ("SD_Statut", s("statut")),
    ]
}

/// Relit un fichier modifié hors de SilverDoc : date, auteur, texte (pour la recherche).
/// Renvoie true si quelque chose a changé.
fn refresh_file(c: &Connection, id: i64, path: &FsPath) -> bool {
    let Some(n) = node(c, id) else { return false };
    let m = mtime(path);
    if m == 0 || n.content["file"]["mtime"].as_i64() == Some(m) { return false; }
    let mut content = n.content.clone();
    let is_docx = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx"));
    let mut author = String::new();
    if is_docx {
        if let Ok(data) = std::fs::read(path) {
            author = docx_last_author(&data);
            content["file"]["text"] = json!(docx_text(&data));
        }
    }
    content["file"]["mtime"] = json!(m);
    content["file"]["size"] = json!(std::fs::metadata(path).map(|x| x.len()).unwrap_or(0));
    if !author.is_empty() { content["file"]["modified_by"] = json!(author); }
    if content["file"]["seen"].as_i64().is_none() { content["file"]["seen"] = json!(m); }
    let by = if author.is_empty() { n.content["file"]["modified_by"].as_str().unwrap_or("").to_string() } else { author };
    let _ = c.execute(
        "UPDATE pages SET content=?1, updated_at=datetime(?2, 'unixepoch'), updated_by=CASE WHEN ?3='' THEN updated_by ELSE ?3 END WHERE id=?4",
        params![content.to_string(), m, by, id],
    );
    true
}

fn mark_seen(c: &Connection, id: i64) {
    if let Some(n) = node(c, id) {
        let mut content = n.content;
        if let Some(m) = content["file"]["mtime"].as_i64() {
            content["file"]["seen"] = json!(m);
            let _ = c.execute("UPDATE pages SET content=?1 WHERE id=?2", params![content.to_string(), id]);
        }
    }
}

/// « Nouvelle version » d'un document Word : copie de l'ancienne version dans _Versions,
/// puis mise à jour du cartouche et de l'historique dans le fichier.
pub fn on_new_version(c: &Connection, id: i64, keep_copy: bool) -> Option<String> {
    let path = file_path(c, id)?;
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx")) { return None; }
    if !path.is_file() { return Some("Fichier introuvable : la version est notée dans SilverDoc seulement.".into()); }
    if let Some(who) = locked_by(&path) { return Some(format!("Le document est ouvert par {who} : la version est notée dans SilverDoc, le cartouche du fichier sera à jour à la prochaine version (ou fermez-le et recommencez).")); }
    let d = crate::doc::resolve_doc(c, id).ok()?;
    let data = std::fs::read(&path).ok()?;
    let hist = d["history"].as_array().and_then(|a| a.last()).cloned().unwrap_or(json!({}));
    let g = |k: &str| hist[k].as_str().unwrap_or("").to_string();
    let (date, ver, aut, desc, pages) = (g("date"), g("version"), g("auteur"), g("description"), g("pages"));
    let pages = if pages.is_empty() { "–".to_string() } else { pages };
    if keep_copy {
        let dir = path.parent()?.join("_Versions");
        let prev = d["history"].as_array().and_then(|a| a.len().checked_sub(2).and_then(|i| a.get(i))).and_then(|h| h["version"].as_str()).unwrap_or("1.0").to_string();
        let stem = path.file_stem()?.to_string_lossy().to_string();
        if std::fs::create_dir_all(&dir).is_ok() { let _ = std::fs::copy(&path, dir.join(format!("{stem} V{prev}.docx"))); }
    }
    let mut props = doc_props(&d);
    // Date de modification = date de la nouvelle version
    for p in props.iter_mut() { if p.0 == "SD_Updated" { p.1 = date.clone(); } }
    match patch_docx(&data, &props, Some([&date, &ver, &aut, &desc, &pages])) {
        Ok(out) => {
            if let Err(e) = std::fs::write(&path, out) { return Some(format!("Écriture du fichier impossible : {e}")); }
            refresh_file(c, id, &path);
            mark_seen(c, id);
            None
        }
        Err(e) => Some(format!("Mise à jour du cartouche impossible : {e}")),
    }
}

// ---------- Tableau de bord ----------

/// Éléments du dossier projet que l'utilisateur ne veut pas suivre (dont les exports de SilverDoc).
fn ignored_list(c: &Connection, space: i64) -> HashSet<String> {
    c.query_row("SELECT value FROM settings WHERE key=?1", [format!("ignore_{space}")], |r| r.get::<_, String>(0)).ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok()).unwrap_or_default().into_iter().collect()
}

pub fn add_ignored(c: &Connection, space: i64, rels: &[String]) {
    let mut l = ignored_list(c, space);
    l.extend(rels.iter().cloned());
    let mut v: Vec<String> = l.into_iter().collect();
    v.sort();
    let _ = c.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![format!("ignore_{space}"), json!(v).to_string()]);
}

/// Un fichier écrit par SilverDoc (export, PDF) n'est pas proposé au rattachement.
pub fn ignore_written(c: &Connection, path: &FsPath) {
    let spaces: Vec<i64> = c.prepare("SELECT id FROM spaces").and_then(|mut st| st.query_map([], |r| r.get(0))?.collect()).unwrap_or_default();
    for sp in spaces {
        if let Some(root) = space_root(c, sp) {
            if path.starts_with(&root) { add_ignored(c, sp, &[rel(&root, path)]); }
        }
    }
}

async fn ignore(State(s): State<AppState>, Path(space): Path<i64>, Json(b): Json<AdoptIn>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let all: Vec<String> = b.dirs.into_iter().chain(b.files).collect();
    add_ignored(&c, space, &all);
    Ok(Json(json!({"ignored": all.len()})))
}

fn rel(root: &FsPath, p: &FsPath) -> String {
    p.strip_prefix(root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_else(|_| p.to_string_lossy().to_string())
}

/// Parcours du dossier projet : dossiers et fichiers (sans les fichiers temporaires).
fn walk(dir: &FsPath, depth: usize, dirs: &mut Vec<PathBuf>, files: &mut Vec<PathBuf>) {
    if depth > 8 || dirs.len() + files.len() > 5000 { return; }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        if ignored(&name) { continue; }
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => { dirs.push(p.clone()); walk(&p, depth + 1, dirs, files); }
            Ok(_) => files.push(p),
            Err(_) => {}
        }
    }
}

/// État d'un espace projet : documents suivis, éléments à rattacher, éléments manquants.
/// Les dossiers et documents ajoutés dans Teams sont d'abord intégrés automatiquement.
pub fn scan(c: &Connection, space: i64) -> R<Value> {
    auto_adopt(c, space);
    scan_once(c, space)
}

fn scan_once(c: &Connection, space: i64) -> R<Value> {
    let meta = crate::doc::space_meta(c, space);
    let Some(root) = space_root(c, space) else {
        return Ok(json!({"root": null, "projet": meta["type"] == "projet"}));
    };
    let ok = root.is_dir();
    let mut known_dirs: HashMap<PathBuf, i64> = HashMap::new();
    let mut missing_dirs = vec![];
    let folders: Vec<(i64, String)> = c.prepare("SELECT id, title FROM pages WHERE space_id=?1 AND kind='dossier' AND is_template=0")?.query_map([space], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for (id, title) in &folders {
        if let Some(d) = folder_dir(c, *id) {
            if ok && !d.is_dir() { missing_dirs.push(json!({"id": id, "title": title, "rel": rel(&root, &d)})); }
            known_dirs.insert(d, *id);
        }
    }
    let files: Vec<i64> = c.prepare("SELECT id FROM pages WHERE space_id=?1 AND kind='fichier' AND is_template=0")?.query_map([space], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut known_files: HashSet<PathBuf> = HashSet::new();
    let mut docs = vec![];
    for id in files {
        let path = file_path(c, id);
        let exists = path.as_ref().is_some_and(|p| p.is_file());
        if let Some(p) = path.as_ref().filter(|_| exists) { refresh_file(c, id, p); }
        let n = node(c, id).ok_or_else(not_found)?;
        let d = crate::doc::resolve_doc(c, id)?;
        let f = &n.content["file"];
        let m = f["mtime"].as_i64().unwrap_or(0);
        docs.push(json!({
            "id": id, "title": n.title, "parent_id": n.parent, "name": f["name"], "rel": path.as_ref().map(|p| rel(&root, p)),
            "exists": exists, "mtime": m, "modified_by": f["modified_by"], "changed": exists && m > f["seen"].as_i64().unwrap_or(0),
            "locked_by": path.as_ref().filter(|_| exists).and_then(|p| locked_by(p)),
            "version": d["version"], "statut": d["statut"], "type_doc": d["type_doc"], "processus": d["processus"], "sous_processus": d["sous_processus"],
            "classification": d["classification"], "valideur": d["valideur"],
        }));
        if let Some(p) = path { known_files.insert(p); }
    }
    let (mut dirs, mut disk_files) = (vec![], vec![]);
    if ok { walk(&root, 0, &mut dirs, &mut disk_files); }
    let ign = ignored_list(c, space);
    let skip = |p: &PathBuf| { let r = rel(&root, p); ign.contains(&r) || ign.iter().any(|i| r.starts_with(&format!("{i}/"))) };
    let orphan_dirs: Vec<Value> = dirs.iter().filter(|d| !known_dirs.contains_key(*d) && !skip(d)).map(|d| json!({"rel": rel(&root, d)})).collect();
    let orphan_files: Vec<Value> = disk_files.iter().filter(|f| !known_files.contains(*f) && !skip(f)).map(|f| json!({"rel": rel(&root, f), "mtime": mtime(f), "size": std::fs::metadata(f).map(|m| m.len()).unwrap_or(0)})).collect();
    Ok(json!({
        "projet": meta["type"] == "projet", "root": root.to_string_lossy(), "root_ok": ok, "url": meta["url"],
        "docs": docs, "orphan_dirs": orphan_dirs, "orphan_files": orphan_files, "missing_dirs": missing_dirs,
    }))
}

async fn space_files(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    Ok(Json(scan(&c, id)?))
}

async fn overview(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let ids: Vec<i64> = c.prepare("SELECT id FROM spaces ORDER BY position, id")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut out = vec![];
    for id in ids {
        if space_root(&c, id).is_none() { continue; }
        let v = scan(&c, id)?;
        let docs = v["docs"].as_array().cloned().unwrap_or_default();
        out.push(json!({
            "space": id, "root_ok": v["root_ok"], "docs": docs.len(),
            "changed": docs.iter().filter(|d| d["changed"] == true).count(),
            "missing": docs.iter().filter(|d| d["exists"] == false).count(),
            "locked": docs.iter().filter(|d| !d["locked_by"].is_null()).count(),
            "to_adopt": v["orphan_files"].as_array().map(Vec::len).unwrap_or(0) + v["orphan_dirs"].as_array().map(Vec::len).unwrap_or(0),
            "statuts": docs.iter().fold(json!({}), |mut acc, d| { let k = d["statut"].as_str().unwrap_or("Brouillon").to_string(); acc[&k] = json!(acc[&k].as_u64().unwrap_or(0) + 1); acc }),
        }));
    }
    Ok(Json(json!(out)))
}

async fn sync_dirs_route(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let n = sync_dirs(&c, id).map_err(bad)?;
    Ok(Json(json!({"created": n})))
}

#[derive(Deserialize)]
struct AdoptIn {
    #[serde(default)]
    dirs: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
}

/// Rattache à SilverDoc des dossiers et fichiers ajoutés directement dans Teams / OneDrive.
async fn adopt(State(s): State<AppState>, Path(space): Path<i64>, headers: HeaderMap, Json(b): Json<AdoptIn>) -> R<Json<Value>> {
    let author = user_of(&headers);
    let c = s.db.lock().unwrap();
    let root = space_root(&c, space).ok_or_else(|| bad("Aucun dossier OneDrive défini pour ce projet"))?;
    // Chemins relatifs au dossier du projet uniquement (pas de « .. » ni de chemin absolu)
    let inside = |r: &str| !r.is_empty() && FsPath::new(r).components().all(|c| matches!(c, std::path::Component::Normal(_)));
    if b.dirs.iter().chain(&b.files).any(|r| !inside(r)) { return Err(bad("Chemin hors du dossier du projet")); }
    let (folders, files) = adopt_paths(&c, space, &root, &b.dirs, &b.files, &author)?;
    Ok(Json(json!({"folders": folders, "files": files})))
}

/// Crée les dossiers et documents SilverDoc de chemins (relatifs à `root`) présents sur le disque.
fn adopt_paths(c: &Connection, space: i64, root: &FsPath, dirs: &[String], files: &[String], author: &str) -> R<(usize, usize)> {
    // Dossier SilverDoc correspondant à un dossier disque (créé au besoin, parents d'abord)
    fn folder_for(c: &Connection, space: i64, root: &FsPath, d: &FsPath, author: &str, created: &mut usize) -> R<Option<i64>> {
        if d == root { return Ok(None); }
        let ids: Vec<i64> = c.prepare("SELECT id FROM pages WHERE space_id=?1 AND kind='dossier' AND is_template=0")?.query_map([space], |r| r.get(0))?.collect::<Result<_, _>>()?;
        if let Some(id) = ids.into_iter().find(|id| folder_dir(c, *id).as_deref() == Some(d)) { return Ok(Some(id)); }
        let parent = match d.parent() { Some(p) if p.starts_with(root) => folder_for(c, space, root, p, author, created)?, _ => None };
        let name = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        // Le titre reprend le nom du dossier ; s'il n'est pas un nom « sûr », l'emplacement est mémorisé tel quel
        let setting = if safe_name(&name) == name { String::new() } else { name.clone() };
        let pc = parent.and_then(|p| node(c, p)).map(|n| n.content["folder"].clone()).unwrap_or(json!({}));
        let folder = json!({"color": pc["color"].as_str().unwrap_or("#1e3a8a"), "processus": pc["processus"].as_str().unwrap_or(""), "path": setting});
        c.execute(
            "INSERT INTO pages(space_id, parent_id, title, kind, content, created_by, updated_by, position) VALUES (?1, ?2, ?3, 'dossier', ?4, ?5, ?5, (SELECT COALESCE(MAX(position),0)+1 FROM pages WHERE space_id IS ?1 AND parent_id IS ?2))",
            params![space, parent, name, json!({"blocks": [], "meta": {"deps": [], "tables": []}, "folder": folder}).to_string(), author],
        )?;
        *created += 1;
        Ok(Some(c.last_insert_rowid()))
    }
    let mut created = 0;
    let mut dirs = dirs.to_vec();
    dirs.sort();
    dirs.dedup();
    // Un même fichier n'est rattaché qu'une fois (doublons de la requête ou fichier déjà suivi)
    let tracked: HashSet<PathBuf> = c.prepare("SELECT id FROM pages WHERE space_id=?1 AND kind='fichier' AND is_template=0")?.query_map([space], |r| r.get::<_, i64>(0))?.filter_map(|x| x.ok()).filter_map(|id| file_path(c, id)).collect();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for r in &dirs {
        let d = root.join(r);
        if d.is_dir() && d.starts_with(root) { folder_for(c, space, root, &d, author, &mut created)?; }
    }
    let mut docs = 0;
    for r in files {
        let f = root.join(r);
        if !f.is_file() || !f.starts_with(root) || tracked.contains(&f) || !seen.insert(f.clone()) { continue; }
        let parent = match f.parent() { Some(p) => folder_for(c, space, root, p, author, &mut created)?, None => None };
        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let title = f.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| name.clone());
        c.execute(
            "INSERT INTO pages(space_id, parent_id, title, kind, content, created_by, updated_by, position) VALUES (?1, ?2, ?3, 'fichier', ?4, ?5, ?5, (SELECT COALESCE(MAX(position),0)+1 FROM pages WHERE space_id IS ?1 AND parent_id IS ?2))",
            params![space, parent, title, json!({"blocks": [], "meta": {"deps": [], "tables": []}, "file": {"name": name}}).to_string(), author],
        )?;
        let id = c.last_insert_rowid();
        refresh_file(c, id, &f);
        mark_seen(c, id);
        docs += 1;
    }
    Ok((created, docs))
}

/// Intègre directement les dossiers et documents créés à la main dans Teams / OneDrive
/// (hors éléments écartés avec « Ignorer » ou supprimés dans SilverDoc). Renvoie le nombre d'éléments ajoutés.
pub fn auto_adopt(c: &Connection, space: i64) -> usize {
    let Some(root) = space_root(c, space).filter(|r| r.is_dir()) else { return 0 };
    let Ok(v) = scan_once(c, space) else { return 0 };
    let list = |k: &str| v[k].as_array().map(|a| a.iter().filter_map(|x| x["rel"].as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default();
    let (dirs, files) = (list("orphan_dirs"), list("orphan_files"));
    if dirs.is_empty() && files.is_empty() { return 0; }
    let author = files.iter().find_map(|f| std::fs::read(root.join(f)).ok().map(|d| docx_last_author(&d)).filter(|a| !a.is_empty())).unwrap_or_else(|| "Teams".to_string());
    match adopt_paths(c, space, &root, &dirs, &files, &author) {
        Ok((a, b)) => { if a + b > 0 { crate::log_line(&format!("Teams : {a} dossier(s) et {b} document(s) intégrés dans l'espace {space}")); } a + b }
        Err(_) => 0,
    }
}

/// Avant la suppression d'un dossier ou d'un document dans SilverDoc : son contenu suit sur le disque,
/// et l'élément, qui reste dans Teams (rien n'est jamais supprimé du disque), n'est plus réintégré.
pub fn before_delete(c: &Connection, id: i64) {
    let Some(n) = node(c, id) else { return };
    let Some(root) = space_root(c, n.space) else { return };
    let path = match n.kind.as_str() {
        "dossier" => folder_dir(c, id),
        "fichier" => file_path(c, id),
        _ => None,
    };
    if n.kind == "dossier" {
        // Les pages du dossier remontent d'un niveau : leurs fichiers et sous-dossiers aussi
        let kids: Vec<i64> = c.prepare("SELECT id FROM pages WHERE parent_id=?1").and_then(|mut st| st.query_map([id], |r| r.get(0))?.collect()).unwrap_or_default();
        for k in kids {
            let b = before_change(c, k);
            let _ = c.execute("UPDATE pages SET parent_id=(SELECT parent_id FROM pages WHERE id=?1) WHERE id=?2", [id, k]);
            let _ = after_change(c, k, b);
            let _ = c.execute("UPDATE pages SET parent_id=?1 WHERE id=?2", [id, k]);
        }
    }
    if let Some(p) = path.filter(|p| p.exists() && p.starts_with(&root) && p != &root) { add_ignored(c, n.space, &[rel(&root, &p)]); }
}

async fn seen(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    mark_seen(&c, id);
    Ok(Json(json!({"ok": true})))
}

async fn seen_all(State(s): State<AppState>, Path(space): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let ids: Vec<i64> = c.prepare("SELECT id FROM pages WHERE space_id=?1 AND kind='fichier'")?.query_map([space], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for id in ids { mark_seen(&c, id); }
    Ok(Json(json!({"ok": true})))
}

/// Fiche d'un document fichier : emplacement, état, aperçu du texte, adresse web (SharePoint).
async fn file_info(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let n = node(&c, id).ok_or_else(not_found)?;
    let path = file_path(&c, id);
    let exists = path.as_ref().is_some_and(|p| p.is_file());
    if let Some(p) = path.as_ref().filter(|_| exists) { refresh_file(&c, id, p); }
    let n2 = node(&c, id).unwrap_or(n);
    let root = space_root(&c, n2.space);
    let meta = crate::doc::space_meta(&c, n2.space);
    let f = &n2.content["file"];
    let web = match (meta["url"].as_str().filter(|u| u.starts_with("https://")), &root, &path) {
        (Some(u), Some(r), Some(p)) => p.strip_prefix(r).ok().map(|x| {
            let enc: Vec<String> = x.iter().map(|seg| url_encode(&seg.to_string_lossy())).collect();
            format!("{}/{}?web=1", u.trim_end_matches('/'), enc.join("/"))
        }),
        _ => None,
    };
    Ok(Json(json!({
        "path": path.as_ref().map(|p| p.to_string_lossy()), "dir": path.as_ref().and_then(|p| p.parent()).map(|p| p.to_string_lossy()),
        "rel": match (&root, &path) { (Some(r), Some(p)) => Some(rel(r, p)), _ => None },
        "name": f["name"], "exists": exists, "mtime": f["mtime"], "size": f["size"], "modified_by": f["modified_by"],
        "changed": exists && f["mtime"].as_i64().unwrap_or(0) > f["seen"].as_i64().unwrap_or(0),
        "locked_by": path.as_ref().filter(|_| exists).and_then(|p| locked_by(p)),
        "text": f["text"].as_str().map(|t| t.chars().take(6000).collect::<String>()), "web": web, "root_set": root.is_some(),
    })))
}

fn url_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[derive(Deserialize)]
struct OpenIn {
    #[serde(default)]
    page: Option<i64>,
    #[serde(default)]
    space: Option<i64>,
    #[serde(default)]
    path: Option<String>,
    /// Ouvrir le dossier qui contient le fichier plutôt que le fichier
    #[serde(default)]
    folder: bool,
}

/// Ouvre un document (Word…) ou un dossier (Explorateur) sur le poste.
async fn open(State(s): State<AppState>, Json(b): Json<OpenIn>) -> R<Json<Value>> {
    let target = {
        let c = s.db.lock().unwrap();
        match (b.page, b.space, &b.path) {
            (Some(id), _, _) => {
                let n = node(&c, id).ok_or_else(not_found)?;
                match n.kind.as_str() {
                    "dossier" => { ensure_dir(&c, id).map_err(bad)?; folder_dir(&c, id) }
                    "fichier" => file_path(&c, id).map(|p| if b.folder { p.parent().map(|x| x.to_path_buf()).unwrap_or(p) } else { p }),
                    _ => container_dir(&c, n.parent, n.space, 0),
                }
            }
            (None, Some(sp), _) => space_root(&c, sp),
            (None, None, Some(p)) => Some(PathBuf::from(p)),
            _ => None,
        }
    }.ok_or_else(|| bad("Aucun emplacement sur disque pour cet élément"))?;
    if !target.exists() { return Err(bad(format!("Introuvable : {}", target.display()))); }
    let ext = target.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if target.is_file() && ["exe", "bat", "cmd", "com", "ps1", "vbs", "js", "jse", "wsf", "msi", "lnk", "scr", "hta", "reg"].contains(&ext.as_str()) {
        return Err(bad("Ce type de fichier ne s'ouvre pas depuis SilverDoc"));
    }
    crate::open_path(&target.to_string_lossy());
    Ok(Json(json!({"ok": true, "path": target.to_string_lossy()})))
}

// ---------- PowerShell (Windows) ----------

#[cfg(windows)]
async fn powershell(script: &str, envs: &[(&str, String)], timeout_s: u64) -> R<String> {
    let full = format!("[Console]::OutputEncoding=[System.Text.Encoding]::UTF8\n{script}");
    let mut cmd = tokio::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-STA", "-ExecutionPolicy", "Bypass", "-Command", "-"])
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
        .creation_flags(0x0800_0000);
    for (k, v) in envs { cmd.env(k, v); }
    let mut child = cmd.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin.write_all(full.as_bytes()).await?;
    }
    let out = tokio::time::timeout(std::time::Duration::from_secs(timeout_s), child.wait_with_output()).await.map_err(|_| bad("Délai dépassé"))??;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().chars().take(400).collect::<String>();
        return Err(bad(if err.is_empty() { "Échec de la commande Windows".to_string() } else { err }));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().trim_start_matches('\u{feff}').to_string())
}

#[cfg(not(windows))]
async fn powershell(_script: &str, _envs: &[(&str, String)], _timeout_s: u64) -> R<String> {
    Err(crate::api::AppError(axum::http::StatusCode::NOT_IMPLEMENTED, "Disponible sous Windows uniquement".into()))
}

/// Bibliothèques Teams / SharePoint synchronisées par OneDrive sur ce poste.
async fn onedrive_libraries() -> R<Json<Value>> {
    let script = r#"$out=@()
$k='HKCU:\Software\SyncEngines\Providers\OneDrive'
if (Test-Path $k) { Get-ChildItem $k | ForEach-Object { $p = Get-ItemProperty $_.PSPath; if ($p.MountPoint) { $out += [pscustomobject]@{path=[string]$p.MountPoint; url=[string]$p.UrlNamespace; type=[string]$p.LibraryType} } } }
ConvertTo-Json -InputObject @($out) -Compress"#;
    let mut libs: Vec<Value> = match powershell(script, &[], 20).await {
        Ok(s) => serde_json::from_str::<Value>(&s).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default(),
        Err(_) => vec![],
    };
    libs.retain(|l| l["path"].as_str().is_some_and(|p| FsPath::new(p).is_dir()));
    // Repli : dossiers de l'organisation à côté de « OneDrive - Organisation »
    if let (Some(od), Some(home)) = (std::env::var_os("OneDriveCommercial"), std::env::var_os("USERPROFILE")) {
        let od = PathBuf::from(od);
        if let Some(org) = od.file_name().and_then(|n| n.to_str()).and_then(|n| n.split_once(" - ")).map(|x| x.1.to_string()) {
            if let Ok(rd) = std::fs::read_dir(PathBuf::from(home).join(org)) {
                for e in rd.flatten().filter(|e| e.path().is_dir()) {
                    let p = e.path().to_string_lossy().to_string();
                    if !libs.iter().any(|l| l["path"] == p.as_str()) { libs.push(json!({"path": p, "url": "", "type": "teamsite"})); }
                }
            }
        }
    }
    for l in libs.iter_mut() {
        let p = l["path"].as_str().unwrap_or("").to_string();
        l["name"] = json!(FsPath::new(&p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(p));
    }
    libs.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(Json(json!(libs)))
}

#[derive(Deserialize)]
struct PickIn {
    #[serde(default)]
    start: String,
    #[serde(default)]
    title: String,
}

/// Fenêtre Windows de choix d'un dossier.
async fn pick_folder(Json(b): Json<PickIn>) -> R<Json<Value>> {
    let script = r#"Add-Type -AssemblyName System.Windows.Forms
$f = New-Object System.Windows.Forms.FolderBrowserDialog
$f.Description = $env:SD_TITLE
$f.ShowNewFolderButton = $true
if ($env:SD_START -and (Test-Path -LiteralPath $env:SD_START)) { $f.SelectedPath = $env:SD_START }
$owner = New-Object System.Windows.Forms.Form -Property @{TopMost=$true; ShowInTaskbar=$false}
if ($f.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) { $f.SelectedPath }"#;
    let title = if b.title.trim().is_empty() { "Choisir un dossier".to_string() } else { b.title };
    let out = powershell(script, &[("SD_START", b.start), ("SD_TITLE", title)], 600).await?;
    Ok(Json(if out.is_empty() { json!({"cancel": true}) } else { json!({"path": out}) }))
}

/// Conversion d'un .docx en PDF par Word (installé sur le poste).
pub async fn word_to_pdf(docx: &FsPath, pdf: &FsPath) -> R<()> {
    let script = r#"$w = New-Object -ComObject Word.Application
$w.Visible = $false
try { $d = $w.Documents.Open($env:SD_IN, $false, $true); $d.ExportAsFixedFormat($env:SD_OUT, 17); $d.Close($false) } finally { $w.Quit() }"#;
    powershell(script, &[("SD_IN", docx.to_string_lossy().to_string()), ("SD_OUT", pdf.to_string_lossy().to_string())], 180).await?;
    if !pdf.is_file() { return Err(bad("Word n'a pas produit de PDF")); }
    Ok(())
}

#[derive(Deserialize)]
struct PdfIn {
    /// Dossier de destination ; vide = à côté du document
    #[serde(default)]
    dir: String,
}

/// PDF d'un document Word, enregistré à côté du document ou dans le dossier choisi.
async fn file_pdf(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<PdfIn>) -> R<Json<Value>> {
    let src = { let c = s.db.lock().unwrap(); file_path(&c, id) }.ok_or_else(|| bad("Pas de fichier pour ce document"))?;
    if !src.is_file() { return Err(bad("Fichier introuvable")); }
    let dir = if b.dir.trim().is_empty() { src.parent().map(|p| p.to_path_buf()).ok_or_else(|| bad("Dossier introuvable"))? } else { PathBuf::from(b.dir.trim()) };
    if !dir.is_dir() { return Err(bad("Dossier de destination introuvable")); }
    let out = dir.join(format!("{}.pdf", src.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "document".into())));
    word_to_pdf(&src, &out).await?;
    ignore_written(&s.db.lock().unwrap(), &out);
    Ok(Json(json!({"path": out.to_string_lossy()})))
}

// ---------- Création à partir d'un modèle ----------

/// Modèles de documents : pages modèles de type « fichier » (modifiables dans Templates).
async fn models(State(s): State<AppState>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let mut st = c.prepare("SELECT id, title, summary, doc FROM pages WHERE is_template=1 AND kind='fichier' ORDER BY position, title")?;
    let rows: Vec<Value> = st.query_map([], |r| {
        let doc: Value = serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(json!({}));
        Ok(json!({"id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "summary": r.get::<_, String>(2)?, "type_doc": doc["type_doc"], "dossier_cible": doc["dossier_cible"], "icon": doc["icon"], "classification": doc["classification"]}))
    })?.collect::<Result<_, _>>()?;
    Ok(Json(json!(rows)))
}

#[derive(Deserialize)]
struct NewDocIn {
    space_id: i64,
    parent_id: Option<i64>,
    model_id: Option<i64>,
    title: String,
    #[serde(default)]
    doc: Value,
}

/// Les consignes des sections vides deviennent du texte en italique dans le document Word.
fn hints_as_text(blocks: &[Value]) -> Vec<Value> {
    blocks.iter().map(|b| {
        let mut b = b.clone();
        let empty = b["text"].as_str().is_none_or(|t| t.trim().is_empty());
        if empty {
            if let Some(h) = b["hint"].as_str().filter(|h| !h.trim().is_empty()) {
                b["text"] = json!(h.lines().map(|l| if l.trim().is_empty() { String::new() } else { format!("*{}*", l.trim()) }).collect::<Vec<_>>().join("\n"));
            }
        }
        b
    }).collect()
}

/// Nouveau document Word à la charte, créé dans le dossier OneDrive du dossier choisi.
async fn new_document(State(s): State<AppState>, headers: HeaderMap, Json(b): Json<NewDocIn>) -> R<Json<Value>> {
    let author = user_of(&headers);
    let title = b.title.trim().to_string();
    if title.is_empty() { return Err(bad("Titre obligatoire")); }
    let c = s.db.lock().unwrap();
    let root = space_root(&c, b.space_id).ok_or_else(|| bad("Définissez d'abord le dossier OneDrive / Teams du projet (menu ⋯ des espaces)"))?;
    if !root.is_dir() { return Err(bad(format!("Dossier du projet introuvable : {}", root.display()))); }
    let dir = container_dir(&c, b.parent_id, b.space_id, 0).ok_or_else(|| bad("Ce dossier n'a pas d'emplacement sur OneDrive"))?;
    std::fs::create_dir_all(&dir).map_err(|e| bad(format!("Création du dossier impossible : {e}")))?;
    let (blocks, model_doc) = match b.model_id {
        Some(m) => {
            let (content, doc): (String, String) = c.query_row("SELECT content, doc FROM pages WHERE id=?1 AND is_template=1", [m], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.ok_or_else(|| bad("Modèle introuvable"))?;
            let content: Value = serde_json::from_str(&content).unwrap_or(json!({}));
            (hints_as_text(content["blocks"].as_array().map(Vec::as_slice).unwrap_or(&[])), serde_json::from_str::<Value>(&doc).unwrap_or(json!({})))
        }
        None => (vec![], json!({})),
    };
    // Nom de fichier libre dans le dossier
    let base = safe_name(&title);
    let mut name = format!("{base}.docx");
    let mut i = 2;
    while dir.join(&name).exists() { name = format!("{base} ({i}).docx"); i += 1; }
    c.execute(
        "INSERT INTO pages(space_id, parent_id, title, kind, content, created_by, updated_by, position) VALUES (?1, ?2, ?3, 'fichier', ?4, ?5, ?5, (SELECT COALESCE(MAX(position),0)+1 FROM pages WHERE space_id IS ?1 AND parent_id IS ?2))",
        params![b.space_id, b.parent_id, title, json!({"blocks": blocks, "meta": {"deps": [], "tables": []}, "file": {"name": name}}).to_string(), author],
    )?;
    let id = c.last_insert_rowid();
    // Fiche : celle du modèle (type de document…) puis les choix de l'assistant
    let mut fiche = json!({});
    for k in ["type_doc", "classification", "nature", "destination", "sous_nature"] {
        if let Some(v) = model_doc[k].as_str().filter(|v| !v.is_empty()) { fiche[k] = json!(v); }
    }
    if let Some(o) = b.doc.as_object() { for (k, v) in o { fiche[k] = v.clone(); } }
    fiche["statut"] = json!(fiche["statut"].as_str().filter(|s| !s.is_empty()).unwrap_or("Brouillon"));
    crate::doc::merge_doc(&c, id, &fiche)?;
    let data = crate::export::build_docx_page(&c, id)?;
    let data = set_core_author(&data, &author).unwrap_or(data);
    let path = dir.join(&name);
    if let Err(e) = std::fs::write(&path, &data) {
        c.execute("DELETE FROM pages WHERE id=?1", [id])?;
        return Err(bad(format!("Écriture de {} impossible : {e}", path.display())));
    }
    // Le fichier fait foi : la structure du modèle n'est plus gardée dans la page
    let mut content = node(&c, id).map(|n| n.content).unwrap_or(json!({}));
    content["blocks"] = json!([]);
    c.execute("UPDATE pages SET content=?1 WHERE id=?2", params![content.to_string(), id])?;
    refresh_file(&c, id, &path);
    mark_seen(&c, id);
    Ok(Json(json!({"id": id, "path": path.to_string_lossy()})))
}

// ---------- Modèles fournis ----------

fn hd(id: usize, text: &str) -> Value { json!({"id": format!("b{id}"), "type": "heading", "level": 2, "text": text}) }
fn tx(id: usize, hint: &str) -> Value { json!({"id": format!("b{id}"), "type": "text", "text": "", "hint": hint}) }
fn tb(id: usize, rows: &[&[&str]]) -> Value { json!({"id": format!("b{id}"), "type": "table", "header": true, "rows": rows}) }

/// (titre, icône, type de document, dossier conseillé, résumé, sections)
fn builtin_models() -> Vec<(&'static str, &'static str, &'static str, &'static str, &'static str, Vec<Value>)> {
    vec![
        ("Compte-rendu de réunion", "groupe", "Compte-rendu", "Copil", "Participants, points abordés, décisions et plan d'actions.", vec![
            hd(1, "Informations"), tb(2, &[&["Date", "Lieu / Teams", "Animateur", "Rédacteur"], &["", "", "", ""]]),
            hd(3, "Participants"), tb(4, &[&["Nom", "Société / service", "Présent", "Diffusion"], &["", "", "", ""], &["", "", "", ""]]),
            hd(5, "Ordre du jour"), tx(6, "1. Premier sujet\n2. Deuxième sujet"),
            hd(7, "Points abordés"), tx(8, "Résumé des échanges, sujet par sujet."),
            hd(9, "Décisions"), tb(10, &[&["N°", "Décision", "Porteur"], &["D1", "", ""]]),
            hd(11, "Plan d'actions"), tb(12, &[&["N°", "Action", "Responsable", "Échéance", "Statut"], &["A1", "", "", "", "À faire"]]),
            hd(13, "Prochaine réunion"), tx(14, "Date, lieu et sujets prévus."),
        ]),
        ("Cahier des charges", "fichier", "Cahier des charges", "Cible", "Contexte, périmètre, exigences, contraintes et planning.", vec![
            hd(1, "Contexte et objectifs"), tx(2, "Pourquoi ce projet, quels gains sont attendus."),
            hd(3, "Périmètre"), tb(4, &[&["Inclus", "Exclus"], &["", ""]]),
            hd(5, "Existant"), tx(6, "Organisation, outils et processus actuels, points de douleur."),
            hd(7, "Besoins fonctionnels"), tb(8, &[&["Réf.", "Exigence", "Priorité (MoSCoW)", "Commentaire"], &["EF-01", "", "Must", ""]]),
            hd(9, "Exigences techniques et non fonctionnelles"), tx(10, "Performances, sécurité, droits, volumétrie, disponibilité."),
            hd(11, "Interfaces"), tb(12, &[&["Système", "Sens", "Données échangées", "Fréquence"], &["", "", "", ""]]),
            hd(13, "Données et reprise"), tx(14, "Données à reprendre, nettoyage, responsables."),
            hd(15, "Contraintes"), tx(16, "Délais, budget, réglementaire, ressources."),
            hd(17, "Planning et jalons"), tb(18, &[&["Jalon", "Date", "Livrable"], &["", "", ""]]),
            hd(19, "Critères d'acceptation"), tx(20, "Conditions pour prononcer la recette."),
            hd(21, "Glossaire"), tb(22, &[&["Terme", "Définition"], &["", ""]]),
        ]),
        ("Mode opératoire", "procedure", "Mode opératoire", "Documentation & formation", "Pas à pas d'une opération dans Silver, avec captures.", vec![
            hd(1, "Objet"), tx(2, "Ce que permet de faire ce mode opératoire."),
            hd(3, "Domaine d'application"), tx(4, "Sites, services et utilisateurs concernés."),
            hd(5, "Prérequis"), tx(6, "Droits nécessaires, données à préparer, paramétrage."),
            hd(7, "Étapes"), tb(8, &[&["N°", "Action", "Écran / menu Silver", "Résultat attendu"], &["1", "", "", ""], &["2", "", "", ""]]),
            hd(9, "Points d'attention"), tx(10, "Pièges connus, erreurs fréquentes."),
            hd(11, "Contrôles"), tx(12, "Comment vérifier que l'opération est correcte."),
            hd(13, "Annexes"), tx(14, "Captures d'écran, exemples."),
        ]),
        ("Spécification fonctionnelle", "module", "Spécification fonctionnelle", "Cible", "Règles de gestion, écrans, données et paramétrage Silver.", vec![
            hd(1, "Objet"), tx(2, "Fonctionnalité décrite et référence au cahier des charges."),
            hd(3, "Règles de gestion"), tb(4, &[&["RG", "Description", "Exigence liée"], &["RG-01", "", ""]]),
            hd(5, "Écrans et maquettes"), tx(6, "Écrans Silver concernés, maquettes."),
            hd(7, "Données"), tb(8, &[&["Donnée", "Table / champ Silver", "Règle"], &["", "", ""]]),
            hd(9, "Cas d'usage"), tx(10, "Déroulé nominal et cas particuliers."),
            hd(11, "Paramétrage Silver"), tx(12, "Variables d'environnement, tables de paramétrage, droits."),
            hd(13, "Impacts"), tx(14, "Autres modules, interfaces, éditions Crystal."),
        ]),
        ("Cahier de recette", "ok", "Plan de tests", "Maquettage", "Scénarios de test, résultats et anomalies.", vec![
            hd(1, "Objectifs"), tx(2, "Ce que la recette doit valider."),
            hd(3, "Environnement"), tx(4, "Base de test, version de Silver, jeux de données."),
            hd(5, "Scénarios"), tb(6, &[&["ID", "Scénario", "Données", "Résultat attendu", "Résultat obtenu", "OK / KO"], &["T-01", "", "", "", "", ""]]),
            hd(7, "Anomalies"), tb(8, &[&["N°", "Description", "Gravité", "Responsable", "Statut"], &["", "", "", "", ""]]),
            hd(9, "Synthèse"), tx(10, "Taux de réussite, réserves."),
        ]),
        ("PV de recette", "ok", "Recette", "Go / NoGo", "Procès-verbal : résultats, réserves, décision et signatures.", vec![
            hd(1, "Objet"), tx(2, "Périmètre recetté et référence au cahier de recette."),
            hd(3, "Résultats"), tb(4, &[&["Domaine", "Scénarios", "OK", "KO"], &["", "", "", ""]]),
            hd(5, "Réserves"), tb(6, &[&["N°", "Réserve", "Échéance de levée"], &["", "", ""]]),
            hd(7, "Décision"), tx(8, "Accepté / Accepté avec réserves / Refusé."),
            hd(9, "Signatures"), tb(10, &[&["Nom", "Fonction", "Date", "Visa"], &["", "", "", ""], &["", "", "", ""]]),
        ]),
        ("Ordre du jour Copil / KickOff", "planning", "Ordre du jour", "Copil", "Invitation : sujets, intervenants, documents à préparer.", vec![
            hd(1, "Informations"), tb(2, &[&["Date", "Horaire", "Lieu / Teams"], &["", "", ""]]),
            hd(3, "Participants"), tb(4, &[&["Nom", "Rôle"], &["", ""]]),
            hd(5, "Ordre du jour"), tb(6, &[&["Horaire", "Sujet", "Intervenant"], &["", "", ""]]),
            hd(7, "Documents à préparer"), tx(8, "Avancement, budget, risques, décisions attendues."),
        ]),
        ("Note Go / NoGo", "question", "Note de décision", "Go / NoGo", "Critères, risques résiduels, recommandation et décision.", vec![
            hd(1, "Contexte"), tx(2, "Étape concernée (démarrage, bascule…)."),
            hd(3, "Critères"), tb(4, &[&["Critère", "Attendu", "Constaté", "Statut"], &["", "", "", ""]]),
            hd(5, "Risques résiduels"), tx(6, "Risques acceptés et mesures de contournement."),
            hd(7, "Recommandation"), tx(8, "Go / NoGo proposé par l'équipe projet."),
            hd(9, "Décision"), tx(10, "Décision du comité, date et participants."),
        ]),
        ("Registre des risques", "alerte", "Registre des risques", "Management des risques", "Risques, criticité, plan d'action et suivi.", vec![
            hd(1, "Échelles"), tx(2, "Probabilité et impact de 1 (faible) à 4 (fort) ; criticité = probabilité × impact."),
            hd(3, "Risques"), tb(4, &[&["ID", "Risque", "Probabilité", "Impact", "Criticité", "Plan d'action", "Porteur", "Statut"], &["R-01", "", "", "", "", "", "", "Ouvert"]]),
        ]),
        ("Demande de modification", "sync", "Demande de modification", "Management des modifications", "Description, justification, impacts et décision.", vec![
            hd(1, "Demande"), tb(2, &[&["Demandeur", "Date", "Priorité"], &["", "", ""]]),
            hd(3, "Description"), tx(4, "Ce qui doit changer."),
            hd(5, "Justification"), tx(6, "Pourquoi ce changement est nécessaire."),
            hd(7, "Impacts"), tb(8, &[&["Domaine", "Impact"], &["Planning", ""], &["Coût", ""], &["Périmètre", ""], &["Qualité / risques", ""]]),
            hd(9, "Décision"), tx(10, "Acceptée / refusée / reportée, par qui et quand."),
        ]),
        ("Plan de formation", "groupe", "Plan de formation", "Documentation & formation", "Populations, modules, planning et supports.", vec![
            hd(1, "Objectifs"), tx(2, "Compétences attendues à l'issue de la formation."),
            hd(3, "Populations"), tb(4, &[&["Population", "Effectif", "Modules"], &["", "", ""]]),
            hd(5, "Modules"), tb(6, &[&["Module", "Durée", "Public", "Formateur"], &["", "", "", ""]]),
            hd(7, "Planning"), tb(8, &[&["Session", "Date", "Lieu", "Participants"], &["", "", "", ""]]),
            hd(9, "Supports"), tx(10, "Modes opératoires, présentations, base de formation."),
            hd(11, "Évaluation"), tx(12, "Questionnaire, mise en situation."),
        ]),
        ("Note de cadrage", "debut", "Note de cadrage", "Lancement", "Objectifs, périmètre, organisation, planning et budget.", vec![
            hd(1, "Contexte"), tx(2, "Origine du projet."),
            hd(3, "Objectifs"), tx(4, "Objectifs mesurables."),
            hd(5, "Périmètre"), tb(6, &[&["Inclus", "Exclus"], &["", ""]]),
            hd(7, "Organisation"), tb(8, &[&["Rôle", "Nom"], &["Sponsor", ""], &["Chef de projet", ""], &["Key users", ""]]),
            hd(9, "Planning macro"), tb(10, &[&["Phase", "Début", "Fin"], &["", "", ""]]),
            hd(11, "Budget"), tx(12, "Charges internes, prestations, licences."),
            hd(13, "Risques initiaux"), tx(14, "Principaux risques identifiés au lancement."),
        ]),
        ("Document vierge", "fichier", "Documentation", "", "Couverture, historique, sommaire et cartouche, sans sections.", vec![
            hd(1, "Introduction"), tx(2, "Votre texte."),
        ]),
    ]
}

/// Ajoute une seule fois les modèles de documents fournis (un modèle supprimé n'est pas recréé).
pub fn seed_models(c: &Connection) -> anyhow::Result<()> {
    let done: Option<String> = c.query_row("SELECT value FROM settings WHERE key='modeles_word'", [], |r| r.get(0)).optional()?;
    if done.is_some() { return Ok(()); }
    for (i, (title, icon, type_doc, dossier, summary, blocks)) in builtin_models().into_iter().enumerate() {
        let exists: i64 = c.query_row("SELECT COUNT(*) FROM pages WHERE is_template=1 AND kind='fichier' AND title=?1", [title], |r| r.get(0))?;
        if exists > 0 { continue; }
        c.execute(
            "INSERT INTO pages(title, kind, summary, content, is_template, doc, position) VALUES (?1, 'fichier', ?2, ?3, 1, ?4, ?5)",
            params![title, summary, json!({"blocks": blocks, "meta": {"deps": [], "tables": []}}).to_string(), json!({"type_doc": type_doc, "dossier_cible": dossier, "icon": icon}).to_string(), i as i64],
        )?;
    }
    c.execute("INSERT INTO settings(key, value) VALUES ('modeles_word', '1') ON CONFLICT(key) DO UPDATE SET value='1'", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("silverdoc-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn folders_follow_on_disk_and_documents_are_real_files() {
        let root = tmp("projet");
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        crate::db::seed(&c).unwrap();
        c.execute("INSERT INTO spaces(name, meta) VALUES ('CYCLING', ?1)", [json!({"type": "projet", "root": root.to_string_lossy(), "site": "BRI"}).to_string()]).unwrap();
        let sp = c.last_insert_rowid();
        crate::doc::create_process_tree(&c, sp, "Nico").unwrap();
        assert_eq!(sync_dirs(&c, sp).unwrap(), 4 + 2 + 3 + 3 + 6 + 2);
        assert!(root.join("2 - Suivi/Comité de pilotage/Go - NoGo").is_dir());
        assert!(root.join("3 - Exécution/Analyse/Cible").is_dir());
        // Renommer un dossier dans SilverDoc renomme le dossier disque
        let cible: i64 = c.query_row("SELECT id FROM pages WHERE title='Cible'", [], |r| r.get(0)).unwrap();
        let b = before_change(&c, cible);
        c.execute("UPDATE pages SET title='Cible v2' WHERE id=?1", [cible]).unwrap();
        assert!(after_change(&c, cible, b).is_none());
        assert!(root.join("3 - Exécution/Analyse/Cible v2").is_dir() && !root.join("3 - Exécution/Analyse/Cible").exists());
        // Document créé à partir d'un modèle : vrai .docx avec cartouche et propriétés
        let model: i64 = c.query_row("SELECT id FROM pages WHERE is_template=1 AND kind='fichier' AND title='Compte-rendu de réunion'", [], |r| r.get(0)).unwrap();
        let (content, _doc): (String, String) = c.query_row("SELECT content, doc FROM pages WHERE id=?1", [model], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert!(content.contains("Plan d'actions"));
        c.execute("INSERT INTO pages(space_id, parent_id, title, kind, content, created_by) VALUES (?1, ?2, 'CR Copil 1', 'fichier', ?3, 'Nico')",
            params![sp, cible, json!({"blocks": hints_as_text(serde_json::from_str::<Value>(&content).unwrap()["blocks"].as_array().unwrap()), "file": {"name": "CR Copil 1.docx"}}).to_string()]).unwrap();
        let id = c.last_insert_rowid();
        crate::doc::merge_doc(&c, id, &json!({"type_doc": "Compte-rendu", "valideur": "R. Morin"})).unwrap();
        let data = crate::export::build_docx_page(&c, id).unwrap();
        let path = file_path(&c, id).unwrap();
        assert_eq!(path, root.join("3 - Exécution/Analyse/Cible v2/CR Copil 1.docx"));
        std::fs::write(&path, &data).unwrap();
        let text = docx_text(&data);
        assert!(text.contains("Plan d'actions") && text.contains("Participants"), "{text}");
        let custom = read_zip_entry(&data, "docProps/custom.xml").unwrap();
        assert!(custom.contains("SD_Version"), "{custom}");
        // Nouvelle version : propriétés, champs et historique mis à jour dans le fichier
        c.execute("UPDATE pages SET doc=json_set(doc, '$.version', '1.1', '$.history', json('[{\"date\":\"2026-12-19 10:00:00\",\"version\":\"1.1\",\"auteur\":\"Nico\",\"description\":\"Relecture Copil\",\"pages\":\"\"}]')) WHERE id=?1", [id]).unwrap();
        assert!(on_new_version(&c, id, true).is_none());
        let after = std::fs::read(&path).unwrap();
        let doc_xml = read_zip_entry(&after, "word/document.xml").unwrap();
        assert!(doc_xml.contains("Relecture Copil"));
        assert!(read_zip_entry(&after, "docProps/custom.xml").unwrap().contains(">1.1<"));
        let headers: String = (1..4).filter_map(|i| read_zip_entry(&after, &format!("word/header{i}.xml"))).collect();
        assert!(headers.contains(">1.1<"), "version dans l'en-tête");
        assert!(root.join("3 - Exécution/Analyse/Cible v2/_Versions/CR Copil 1 V1.0.docx").is_file());
        // Déplacer le document dans SilverDoc déplace le fichier
        let lancement: i64 = c.query_row("SELECT id FROM pages WHERE title='Lancement'", [], |r| r.get(0)).unwrap();
        let b = before_change(&c, id);
        c.execute("UPDATE pages SET parent_id=?1 WHERE id=?2", [lancement, id]).unwrap();
        assert!(after_change(&c, id, b).is_none());
        assert!(root.join("1 - Lancement/CR Copil 1.docx").is_file());
        // Fichiers et dossiers ajoutés par d'autres dans Teams : intégrés directement
        std::fs::create_dir_all(root.join("Divers/Sous")).unwrap();
        std::fs::write(root.join("Divers/Planning.xlsx"), b"x").unwrap();
        std::fs::write(root.join("1 - Lancement/~$ Copil 1.docx"), b"\x04Paul").unwrap();
        let v = scan(&c, sp).unwrap();
        assert!(v["orphan_dirs"].as_array().unwrap().is_empty() && v["orphan_files"].as_array().unwrap().is_empty(), "{v}");
        let divers: i64 = c.query_row("SELECT id FROM pages WHERE title='Divers' AND kind='dossier'", [], |r| r.get(0)).unwrap();
        let sous: Option<i64> = c.query_row("SELECT parent_id FROM pages WHERE title='Sous' AND kind='dossier'", [], |r| r.get(0)).unwrap();
        assert_eq!(sous, Some(divers));
        let planning = v["docs"].as_array().unwrap().iter().find(|d| d["name"] == "Planning.xlsx").expect("Planning intégré").clone();
        assert_eq!(planning["parent_id"], divers);
        let copil = v["docs"].as_array().unwrap().iter().find(|d| d["name"] == "CR Copil 1.docx").unwrap().clone();
        assert_eq!(copil["locked_by"], "Paul");
        // Supprimé dans SilverDoc : reste dans Teams mais n'est plus réintégré ; le contenu du dossier suit sur le disque
        before_delete(&c, divers);
        c.execute("UPDATE pages SET parent_id=NULL WHERE parent_id=?1", [divers]).unwrap();
        c.execute("DELETE FROM pages WHERE id=?1", [divers]).unwrap();
        assert!(root.join("Planning.xlsx").is_file() && root.join("Sous").is_dir());
        assert_eq!(auto_adopt(&c, sp), 0);
        // Le même fichier demandé deux fois, ou déjà suivi, n'est rattaché qu'une fois
        std::fs::write(root.join("Doublon.docx"), b"x").unwrap();
        let twice = vec!["Doublon.docx".to_string(), "Doublon.docx".to_string()];
        assert_eq!(adopt_paths(&c, sp, &root, &[], &twice, "Nico").unwrap().1, 1);
        assert_eq!(adopt_paths(&c, sp, &root, &[], &twice, "Nico").unwrap().1, 0);
        assert!(file_path(&c, planning["id"].as_i64().unwrap()).unwrap().is_file());
        // Le verrou d'un autre document au nom proche ne compte pas
        std::fs::remove_file(root.join("1 - Lancement/~$ Copil 1.docx")).unwrap();
        std::fs::write(root.join("1 - Lancement/~$1.docx"), b"\x04Paul").unwrap();
        assert!(locked_by(&root.join("1 - Lancement/CR Copil 1.docx")).is_none());
        // Nom commençant par des caractères accentués : verrou raccourci en caractères, pas en octets
        std::fs::write(root.join("1 - Lancement/Étude préalable.docx"), b"x").unwrap();
        std::fs::write(root.join("1 - Lancement/~$ude préalable.docx"), b"\x04Paul").unwrap();
        assert_eq!(locked_by(&root.join("1 - Lancement/Étude préalable.docx")).as_deref(), Some("Paul"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn field_patching() {
        let xml = r#"<w:r><w:instrText> DOCPROPERTY SD_VersionV \* MERGEFORMAT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>V1.0</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>
<w:r><w:instrText> DOCPROPERTY SD_Version \* MERGEFORMAT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1.0</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>
<w:fldSimple w:instr=" DOCPROPERTY SD_Version "><w:r><w:t>1.0</w:t></w:r></w:fldSimple>"#;
        let out = patch_fields(xml, "SD_Version", "2.0");
        assert!(out.contains(">V1.0<"), "SD_VersionV inchangé");
        assert_eq!(out.matches(">2.0<").count(), 2);
    }
}

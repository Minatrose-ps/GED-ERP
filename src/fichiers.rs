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
use crate::api::{AppState, R, atomic, bad, not_found, user_of};
use crate::db::Db;
use axum::{Json, Router, extract::{Path, State}, http::HeaderMap, routing::{get, post}};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use crate::db::NEXT_PAGE_ID;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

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
    root_of(&crate::doc::space_meta(c, space))
}

fn root_of(meta: &Value) -> Option<PathBuf> {
    meta["root"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from)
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
    folder_path(n.content["folder"]["path"].as_str().unwrap_or("").trim(), &n.title, || container_dir(c, n.parent, n.space, depth + 1))
}

/// Emplacement d'un dossier : « - » aucun, chemin absolu, sinon sous-dossier (nom choisi ou titre) de celui du parent.
fn folder_path(setting: &str, title: &str, parent: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    if setting == "-" { return None; }
    if !setting.is_empty() && FsPath::new(setting).is_absolute() { return Some(PathBuf::from(setting)); }
    Some(parent()?.join(if setting.is_empty() { safe_name(title) } else { setting.to_string() }))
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

fn mtime_of(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Fichier OneDrive « en ligne uniquement » : le lire déclencherait son téléchargement.
#[cfg(windows)]
fn online_only(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS
    m.file_attributes() & (0x1000 | 0x4_0000 | 0x40_0000) != 0
}
#[cfg(not(windows))]
fn online_only(_: &std::fs::Metadata) -> bool { false }

/// Forme de comparaison d'un chemin : Windows ne distingue pas les majuscules.
fn key(p: &FsPath) -> String {
    let s = p.to_string_lossy();
    if cfg!(windows) { s.replace('/', "\\").to_lowercase() } else { s.into_owned() }
}

/// Premier nom libre dans `dir` : « Titre.docx », puis « Titre (2).docx »…
pub fn free_name(dir: &FsPath, stem: &str, ext: &str) -> String {
    let ext = if ext.is_empty() { String::new() } else { format!(".{ext}") };
    let mut name = format!("{stem}{ext}");
    let mut i = 2;
    while dir.join(&name).exists() { name = format!("{stem} ({i}){ext}"); i += 1; }
    name
}

/// Écrit un fichier en entier ou pas du tout : une coupure ne laisse jamais un document à moitié écrit.
pub fn write_whole(path: &FsPath, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_file_name(format!("~silverdoc-{}.tmp", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
    std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, path)).inspect_err(|_| { let _ = std::fs::remove_file(&tmp); })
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
    let lay = Layout::load(c, space).map_err(|e| e.to_string())?;
    let mut dirs: Vec<PathBuf> = lay.folders().filter_map(|(_, d)| d).collect();
    dirs.sort(); // parents d'abord
    let mut n = 0;
    for d in dirs {
        if !d.exists() {
            std::fs::create_dir_all(&d).map_err(|e| format!("Création du dossier {} impossible : {e}", d.display()))?;
            n += 1;
        }
    }
    Ok(n)
}

// ---------- Vue d'ensemble d'un espace ----------

/// Page d'un espace, avec ce qu'il faut pour la situer sur le disque et résumer sa fiche.
struct Item { parent: Option<i64>, kind: String, title: String, setting: String, color: String, processus: String, name: String, mtime: i64, size: u64, seen: i64, modified_by: String, to_read: bool, doc: String }

/// Toutes les pages d'un espace lues en une seule requête, et leur emplacement sur le disque
/// (calculé une fois par dossier). Sert à tout ce qui porte sur l'espace entier.
pub struct Layout { root: Option<PathBuf>, meta: Value, items: BTreeMap<i64, Item>, dirs: RefCell<HashMap<i64, Option<PathBuf>>> }

impl Layout {
    pub fn load(c: &Connection, space: i64) -> rusqlite::Result<Layout> {
        let meta = crate::doc::space_meta(c, space);
        let mut st = c.prepare_cached(
            "SELECT id, parent_id, kind, title, x->>'$.folder.path', x->>'$.folder.color', x->>'$.folder.processus',
                    x->>'$.file.name', x->>'$.file.mtime', x->>'$.file.seen', x->>'$.file.modified_by', x->>'$.file.a_lire', doc, x->>'$.file.size'
             FROM (SELECT id, parent_id, kind, title, CASE WHEN kind IN ('dossier','fichier') AND json_valid(content) THEN content ELSE '{}' END AS x,
                          CASE WHEN kind='fichier' THEN doc ELSE '' END AS doc
                   FROM pages WHERE space_id=?1 AND is_template=0)",
        )?;
        let text = |r: &rusqlite::Row, i: usize| -> String {
            match r.get_ref(i) { Ok(rusqlite::types::ValueRef::Text(t)) => String::from_utf8_lossy(t).into_owned(), _ => String::new() }
        };
        let int = |r: &rusqlite::Row, i: usize| r.get_ref(i).ok().and_then(|v| v.as_i64().ok()).unwrap_or(0);
        let items = st.query_map([space], |r| {
            Ok((r.get(0)?, Item {
                parent: r.get(1)?, kind: r.get(2)?, title: r.get(3)?, setting: text(r, 4).trim().to_string(), color: text(r, 5), processus: text(r, 6),
                name: text(r, 7).trim().to_string(), mtime: int(r, 8), seen: int(r, 9), modified_by: text(r, 10), to_read: int(r, 11) != 0, doc: text(r, 12), size: int(r, 13).max(0) as u64,
            }))
        })?.collect::<Result<_, _>>()?;
        Ok(Layout { root: root_of(&meta), meta, items, dirs: RefCell::default() })
    }

    /// Dossier disque des éléments rangés sous `parent` (une page, ou la racine de l'espace).
    fn container(&self, parent: Option<i64>, depth: usize) -> Option<PathBuf> {
        if depth > 40 { return None; }
        let Some(id) = parent else { return self.root.clone() };
        if let Some(d) = self.dirs.borrow().get(&id) { return d.clone(); }
        let it = self.items.get(&id)?;
        let d = if it.kind == "dossier" { folder_path(&it.setting, &it.title, || self.container(it.parent, depth + 1)) } else { self.container(it.parent, depth + 1) };
        self.dirs.borrow_mut().insert(id, d.clone());
        d
    }

    fn folders(&self) -> impl Iterator<Item = (i64, Option<PathBuf>)> + '_ {
        self.items.iter().filter(|(_, i)| i.kind == "dossier").map(|(id, _)| (*id, self.container(Some(*id), 0)))
    }

    fn file(&self, it: &Item) -> Option<PathBuf> {
        if it.kind != "fichier" || it.name.is_empty() { return None; }
        Some(self.container(it.parent, 0)?.join(&it.name))
    }

    /// Emplacement d'un dossier affiché dans l'arbre (relatif au projet) et réglage saisi.
    pub fn shown(&self, id: i64) -> Option<(Option<String>, &str)> {
        let (root, it) = (self.root.as_ref()?, self.items.get(&id)?);
        Some((self.container(Some(id), 0).map(|d| rel(root, &d)), &it.setting))
    }

    /// Dossiers par emplacement : (identifiant, couleur, processus).
    fn known(&self) -> HashMap<String, (i64, String, String)> {
        self.folders().filter_map(|(id, d)| { let i = &self.items[&id]; Some((key(&d?), (id, i.color.clone(), i.processus.clone()))) }).collect()
    }

    /// Processus et sous-processus hérités des dossiers parents.
    fn process(&self, id: i64) -> (String, String) {
        let mut chain = vec![];
        let mut cur = Some(id);
        while let Some(it) = cur.and_then(|i| self.items.get(&i)) {
            chain.push((it.title.as_str(), it.kind == "dossier", it.processus.as_str()));
            cur = it.parent;
            if chain.len() > 30 { break; }
        }
        chain.reverse();
        crate::doc::process_in(&chain)
    }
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
/// suit sur le disque. Rien n'est jamais supprimé. En cas d'erreur, l'appelant annule la modification :
/// SilverDoc et le disque restent d'accord.
pub fn after_change(c: &Connection, id: i64, before: Option<Before>) -> Result<(), String> {
    let (Some(b), Some(mut n)) = (before, node(c, id)) else { return Ok(()) };
    if !space_root(c, n.space).is_some_and(|r| r.is_dir()) { return Ok(()); }
    if b.kind == "dossier" && n.kind == "dossier" {
        let Some(new) = folder_dir_n(c, &n, 0) else { return Ok(()) };
        let create = |d: &FsPath| std::fs::create_dir_all(d).map_err(|e| format!("Création du dossier {} impossible : {e}", d.display()));
        let setting = n.content["folder"]["path"].as_str().unwrap_or("").to_string();
        let Some(old) = b.path.filter(|old| *old != new && setting == b.setting && old.is_dir()) else { return create(&new) };
        // Renommé ou déplacé dans SilverDoc : le dossier est renommé / déplacé sur le disque
        let mut target = new;
        if target.exists() && key(&target) != key(&old) {
            // Un autre dossier porte déjà ce nom à cet endroit : on ne mélange pas leurs contenus
            let (Some(dir), Some(name)) = (target.parent(), target.file_name()) else { return Ok(()) };
            let name = free_name(dir, &name.to_string_lossy(), "");
            target = dir.join(&name);
            n.content["folder"]["path"] = json!(name);
            set_content(c, id, &n.content)?;
        }
        if let Some(p) = target.parent() { create(p)?; }
        std::fs::rename(&old, &target).map_err(|e| format!("Le dossier {} n'a pas pu être renommé ou déplacé sur OneDrive ({e}). Un de ses fichiers est peut-être ouvert : fermez-le et recommencez.", old.display()))
    } else if b.kind == "fichier" {
        let (Some(old), Some(new)) = (b.path, file_path_n(c, &n)) else { return Ok(()) };
        if old == new || !old.is_file() { return Ok(()); }
        if let Some(who) = locked_by(&old) { return Err(format!("« {} » est ouvert par {who} : il doit être fermé pour être déplacé.", n.title)); }
        let Some(dir) = new.parent().map(FsPath::to_path_buf) else { return Ok(()) };
        std::fs::create_dir_all(&dir).map_err(|e| format!("Création du dossier {} impossible : {e}", dir.display()))?;
        let mut target = new;
        if target.exists() && key(&target) != key(&old) {
            // Un autre document a déjà ce nom dans le dossier d'arrivée
            let part = |x: Option<&std::ffi::OsStr>| x.map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            let name = free_name(&dir, &part(target.file_stem()), &part(target.extension()));
            target = dir.join(&name);
            n.content["file"]["name"] = json!(name);
            set_content(c, id, &n.content)?;
        }
        std::fs::rename(&old, &target).map_err(|e| format!("Déplacement du fichier impossible : {e}"))
    } else {
        Ok(())
    }
}

fn set_content(c: &Connection, id: i64, content: &Value) -> Result<(), String> {
    c.execute("UPDATE pages SET content=?1 WHERE id=?2", params![content.to_string(), id]).map(|_| ()).map_err(|e| e.to_string())
}

// ---------- Fichiers Word ----------

/// Le fichier est-il ouvert dans Word / Excel sur un poste synchronisé ? (fichier verrou « ~$… »)
pub fn locked_by(file: &FsPath) -> Option<String> {
    let name = file.file_name()?.to_string_lossy().to_string();
    for e in std::fs::read_dir(file.parent()?).ok()?.flatten() {
        if is_lock_of(&e.file_name().to_string_lossy(), &name) { return Some(lock_owner(&e.path())); }
    }
    None
}

/// Word nomme le verrou « ~$ » + le nom, en retirant 1 ou 2 caractères au début des noms longs.
fn is_lock_of(lock: &str, name: &str) -> bool {
    let Some(rest) = lock.strip_prefix("~$") else { return false };
    let (rn, nn) = (rest.chars().count(), name.chars().count());
    !rest.is_empty() && (rest == name || ((rn + 2 == nn || rn + 1 == nn) && name.ends_with(rest)))
}

fn lock_owner(lock: &FsPath) -> String {
    let bytes = std::fs::read(lock).unwrap_or_default();
    let len = *bytes.first().unwrap_or(&0) as usize;
    bytes.get(1..1 + len).map(|b| String::from_utf8_lossy(b).trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "un autre utilisateur".into())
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
            let name = z.by_index(i)?.name()?.to_string();
            let changed = if name.ends_with(".xml") {
                let mut xml = String::new();
                // Une partie qui n'est pas du texte UTF-8 est gardée telle quelle
                z.by_index(i)?.read_to_string(&mut xml).ok().and_then(|_| edit(&name, xml))
            } else { None };
            match changed {
                Some(x) => { w.start_file(name, o)?; w.write_all(x.as_bytes())?; }
                // Partie inchangée (images…) : recopiée sans être décompressée puis recompressée
                None => w.raw_copy_file(z.by_index_raw(i)?)?,
            }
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
/// Renvoie la nouvelle date et l'auteur si quelque chose a changé.
fn refresh_file(c: &Connection, id: i64, path: &FsPath) -> Option<(i64, String)> {
    let meta = std::fs::metadata(path).ok()?;
    let mut content = node(c, id)?.content;
    let (m, online) = (mtime_of(&meta), online_only(&meta));
    let to_read = content["file"]["a_lire"].as_bool() == Some(true);
    if m == 0 || (content["file"]["mtime"].as_i64() == Some(m) && (!to_read || online)) { return None; }
    let read = if online || !is_docx(path) { None } else { std::fs::read(path).ok() };
    apply_read(c, id, &mut content, m, meta.len(), read.as_deref(), online && is_docx(path))
}

fn is_docx(p: &FsPath) -> bool { p.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx")) }

/// Note dans la page ce qui vient d'être lu. `later` : contenu en ligne, à lire quand il sera téléchargé.
fn apply_read(c: &Connection, id: i64, content: &mut Value, m: i64, size: u64, data: Option<&[u8]>, later: bool) -> Option<(i64, String)> {
    let mut author = String::new();
    if let Some(data) = data {
        author = docx_last_author(data);
        content["file"]["text"] = json!(docx_text(data));
    }
    content["file"]["mtime"] = json!(m);
    content["file"]["size"] = json!(size);
    // Auteur de la dernière modification encore inconnu : ne pas laisser celui de la précédente
    if !author.is_empty() || later { content["file"]["modified_by"] = json!(author); }
    if later { content["file"]["a_lire"] = json!(true); } else if let Some(f) = content["file"].as_object_mut() { f.remove("a_lire"); }
    if content["file"]["seen"].as_i64().is_none() { content["file"]["seen"] = json!(m); }
    let by = content["file"]["modified_by"].as_str().unwrap_or("").to_string();
    c.execute(
        "UPDATE pages SET content=?1, updated_at=datetime(?2, 'unixepoch'), updated_by=CASE WHEN ?3='' THEN updated_by ELSE ?3 END WHERE id=?4",
        params![content.to_string(), m, by, id],
    ).ok()?;
    Some((m, by))
}

/// Lit en arrière-plan les documents Word qui n'étaient qu'en ligne (OneDrive les télécharge) :
/// l'interface n'attend jamais le réseau.
fn read_online_later(db: &Db) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    struct Done;
    impl Drop for Done { fn drop(&mut self) { BUSY.store(false, Ordering::SeqCst); } }
    if BUSY.swap(true, Ordering::SeqCst) { return; }
    let db = db.clone();
    std::thread::spawn(move || {
        let _done = Done;
        let jobs: Vec<(i64, PathBuf)> = {
            let c = db.lock().unwrap();
            let ids: Vec<i64> = c.prepare("SELECT id FROM pages WHERE is_template=0 AND kind='fichier' AND json_valid(content) AND content->>'$.file.a_lire'=1")
                .and_then(|mut st| st.query_map([], |r| r.get(0))?.collect()).unwrap_or_default();
            ids.into_iter().filter_map(|id| Some((id, file_path(&c, id)?))).collect()
        };
        for (id, path) in jobs {
            let (Ok(data), Ok(meta)) = (std::fs::read(&path), std::fs::metadata(&path)) else { continue };
            let c = db.lock().unwrap();
            // Déplacé ou renommé entre-temps : il sera relu au prochain passage
            if file_path(&c, id).as_deref() != Some(&path) { continue; }
            if let Some(mut n) = node(&c, id) { apply_read(&c, id, &mut n.content, mtime_of(&meta), meta.len(), Some(&data), false); }
        }
    });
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
    let data = match std::fs::read(&path) { Ok(d) => d, Err(e) => return Some(format!("Lecture du fichier impossible ({e}) : la version est notée dans SilverDoc seulement.")) };
    let hist = d["history"].as_array().and_then(|a| a.last()).cloned().unwrap_or(json!({}));
    let g = |k: &str| hist[k].as_str().unwrap_or("").to_string();
    let (date, ver, aut, desc, pages) = (g("date"), g("version"), g("auteur"), g("description"), g("pages"));
    let pages = if pages.is_empty() { "–".to_string() } else { pages };
    if keep_copy {
        let dir = path.parent()?.join("_Versions");
        let prev = d["history"].as_array().and_then(|a| a.len().checked_sub(2).and_then(|i| a.get(i))).and_then(|h| h["version"].as_str()).unwrap_or("1.0").to_string();
        let stem = path.file_stem()?.to_string_lossy().to_string();
        // Sans copie de l'ancienne version, le fichier n'est pas modifié
        let copy = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join(free_name(&dir, &safe_name(&format!("{stem} V{prev}")), "docx")), &data));
        if let Err(e) = copy { return Some(format!("Copie de la version précédente impossible ({e}) : le fichier n'a pas été modifié, la version est notée dans SilverDoc seulement.")); }
    }
    let mut props = doc_props(&d);
    // Date de modification = date de la nouvelle version
    for p in props.iter_mut() { if p.0 == "SD_Updated" { p.1 = date.clone(); } }
    match patch_docx(&data, &props, Some([&date, &ver, &aut, &desc, &pages])) {
        Ok(out) => {
            if let Err(e) = write_whole(&path, &out) { return Some(format!("Écriture du fichier impossible : {e}")); }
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
    save_ignored(c, space, l);
}

fn save_ignored(c: &Connection, space: i64, l: HashSet<String>) {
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

/// Contenu d'un dossier projet, lu en un seul parcours.
pub struct Disk { ok: bool, dirs: Vec<PathBuf>, files: Vec<DiskFile>, locks: HashMap<PathBuf, Vec<String>> }
struct DiskFile { path: PathBuf, mtime: i64, size: u64, online: bool }

impl Disk {
    pub fn read(root: &FsPath) -> Disk {
        let mut d = Disk { ok: root.is_dir(), dirs: vec![], files: vec![], locks: HashMap::new() };
        if d.ok { d.walk(root, 0); }
        d
    }

    /// Dossiers et fichiers, sans les fichiers temporaires.
    fn walk(&mut self, dir: &FsPath, depth: usize) {
        if depth > 8 || self.dirs.len() + self.files.len() > 5000 { return; }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("~$") { self.locks.entry(dir.to_path_buf()).or_default().push(name); continue; }
            if ignored(&name) { continue; }
            let Ok(t) = e.file_type() else { continue };
            let path = e.path();
            if t.is_dir() { self.dirs.push(path.clone()); self.walk(&path, depth + 1); continue; }
            let meta = if t.is_symlink() { std::fs::metadata(&path) } else { e.metadata() };
            if let Ok(m) = meta { self.files.push(DiskFile { path, mtime: mtime_of(&m), size: m.len(), online: online_only(&m) }); }
        }
    }

    fn locked_by(&self, file: &FsPath) -> Option<String> {
        let (dir, name) = (file.parent()?, file.file_name()?.to_string_lossy());
        self.locks.get(dir)?.iter().find(|l| is_lock_of(l, &name)).map(|l| lock_owner(&dir.join(l)))
    }

    /// Éléments du dossier qui ne sont ni suivis dans SilverDoc, ni écartés.
    fn orphans(&self, c: &Connection, space: i64, root: &FsPath, lay: &Layout) -> (Vec<&PathBuf>, Vec<&DiskFile>) {
        let dirs: HashSet<String> = lay.folders().filter_map(|(_, d)| d).map(|d| key(&d)).collect();
        let files: HashSet<String> = lay.items.values().filter_map(|i| lay.file(i)).map(|f| key(&f)).collect();
        let ign: HashSet<String> = ignored_list(c, space).iter().map(|r| key(&root.join(r))).collect();
        // Écarté lui-même, ou rangé dans un dossier écarté
        let skip = |p: &FsPath| !ign.is_empty() && p.ancestors().take_while(|a| *a != root).any(|a| ign.contains(&key(a)));
        (
            self.dirs.iter().filter(|d| !dirs.contains(&key(d)) && !skip(d)).collect(),
            self.files.iter().filter(|f| !files.contains(&key(&f.path)) && !skip(&f.path)).collect(),
        )
    }
}

/// Lit le dossier d'un espace projet sans bloquer la base (un dossier réseau peut être lent).
pub fn read_disk(db: &Db, space: i64) -> Option<Disk> {
    let root = space_root(&db.lock().unwrap(), space)?;
    Some(tokio::task::block_in_place(|| Disk::read(&root)))
}

/// État d'un espace projet : documents suivis, éléments à rattacher, éléments manquants.
/// Les dossiers et documents ajoutés dans Teams sont d'abord intégrés automatiquement.
pub fn scan(c: &Connection, space: i64, disk: Option<&Disk>) -> R<Value> {
    let Some(disk) = disk else {
        let meta = crate::doc::space_meta(c, space);
        return Ok(json!({"root": null, "projet": meta["type"] == "projet"}));
    };
    atomic(c, || {
        let lay = auto_adopt(c, space, disk)?.1;
        let Some(root) = lay.root.as_ref() else { return Ok(json!({"root": null, "projet": lay.meta["type"] == "projet"})) };
        let missing_dirs: Vec<Value> = if !disk.ok { vec![] } else {
            let there: HashSet<&PathBuf> = disk.dirs.iter().collect();
            lay.folders().filter_map(|(id, d)| d.map(|d| (id, d))).filter(|(_, d)| !there.contains(d) && !d.is_dir())
                .map(|(id, d)| json!({"id": id, "title": lay.items[&id].title, "rel": rel(root, &d)})).collect()
        };
        let there: HashMap<&FsPath, &DiskFile> = disk.files.iter().map(|f| (f.path.as_path(), f)).collect();
        let mut docs = vec![];
        for (&id, it) in lay.items.iter().filter(|(_, i)| i.kind == "fichier") {
            let path = lay.file(it);
            // Hors du dossier du projet (emplacement personnalisé) : le fichier est regardé directement
            let found = path.as_ref().and_then(|p| match there.get(p.as_path()) {
                Some(f) => Some((f.mtime, f.online)),
                None => std::fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| (mtime_of(&m), online_only(&m))),
            });
            let (mut m, mut by) = (it.mtime, it.modified_by.clone());
            if let (Some(p), Some((t, online))) = (&path, found) {
                if t != it.mtime || (it.to_read && !online) { if let Some((a, b)) = refresh_file(c, id, p) { (m, by) = (a, b); } }
            }
            let exists = found.is_some();
            let lock = path.as_ref().filter(|_| exists).and_then(|p| if there.contains_key(p.as_path()) { disk.locked_by(p) } else { locked_by(p) });
            let d = crate::doc::summary(&serde_json::from_str(&it.doc).unwrap_or(Value::Null), &lay.meta, &it.kind, lay.process(id));
            let seen = if it.seen == 0 { m } else { it.seen };
            docs.push(json!({
                "id": id, "title": it.title, "parent_id": it.parent, "name": it.name, "rel": path.as_ref().map(|p| rel(root, p)),
                "exists": exists, "mtime": m, "modified_by": by, "changed": exists && m > seen, "locked_by": lock,
                "version": d["version"], "statut": d["statut"], "type_doc": d["type_doc"], "processus": d["processus"], "sous_processus": d["sous_processus"],
                "classification": d["classification"], "valideur": d["valideur"],
            }));
        }
        let (dirs, files) = disk.orphans(c, space, root, &lay);
        Ok(json!({
            "projet": lay.meta["type"] == "projet", "root": root.to_string_lossy(), "root_ok": disk.ok, "url": lay.meta["url"], "docs": docs, "missing_dirs": missing_dirs,
            "orphan_dirs": dirs.iter().map(|d| json!({"rel": rel(root, d)})).collect::<Vec<_>>(),
            "orphan_files": files.iter().map(|f| json!({"rel": rel(root, &f.path), "mtime": f.mtime, "size": f.size})).collect::<Vec<_>>(),
        }))
    })
}

async fn space_files(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let disk = read_disk(&s.db, id);
    let v = scan(&s.db.lock().unwrap(), id, disk.as_ref())?;
    if disk.is_some() { read_online_later(&s.db); }
    Ok(Json(v))
}

async fn overview(State(s): State<AppState>) -> R<Json<Value>> {
    let ids: Vec<i64> = s.db.lock().unwrap().prepare("SELECT id FROM spaces ORDER BY position, id")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut out = vec![];
    for id in ids {
        let Some(disk) = read_disk(&s.db, id) else { continue };
        let v = scan(&s.db.lock().unwrap(), id, Some(&disk))?;
        let docs = v["docs"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        out.push(json!({
            "space": id, "root_ok": v["root_ok"], "docs": docs.len(),
            "changed": docs.iter().filter(|d| d["changed"] == true).count(),
            "missing": docs.iter().filter(|d| d["exists"] == false).count(),
            "locked": docs.iter().filter(|d| !d["locked_by"].is_null()).count(),
            "to_adopt": v["orphan_files"].as_array().map(Vec::len).unwrap_or(0) + v["orphan_dirs"].as_array().map(Vec::len).unwrap_or(0),
            "statuts": docs.iter().fold(json!({}), |mut acc, d| { let k = d["statut"].as_str().unwrap_or("Brouillon").to_string(); acc[&k] = json!(acc[&k].as_u64().unwrap_or(0) + 1); acc }),
        }));
    }
    if !out.is_empty() { read_online_later(&s.db); }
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
    let (folders, files) = atomic(&c, || adopt_paths(&c, space, &root, &Layout::load(&c, space)?, &b.dirs, &b.files, &author))?;
    Ok(Json(json!({"folders": folders, "files": files})))
}

/// Dossiers SilverDoc d'un projet, retrouvés par leur emplacement sur le disque et créés au besoin.
struct Folders<'a> { c: &'a Connection, space: i64, root: &'a FsPath, author: &'a str, known: HashMap<String, (i64, String, String)>, created: usize }

impl Folders<'_> {
    /// (identifiant, couleur, processus) du dossier `d`, parents créés d'abord. None pour la racine du projet.
    fn get(&mut self, d: &FsPath) -> R<Option<(i64, String, String)>> {
        if d == self.root { return Ok(None); }
        if let Some(f) = self.known.get(&key(d)) { return Ok(Some(f.clone())); }
        let parent = match d.parent() { Some(p) if p.starts_with(self.root) => self.get(p)?, _ => None };
        let name = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        // Le titre reprend le nom du dossier ; s'il n'est pas un nom « sûr », l'emplacement est mémorisé tel quel
        let setting = if safe_name(&name) == name { "" } else { name.as_str() };
        let (pid, color, processus) = match parent { Some((i, c, p)) => (Some(i), c, p), None => (None, String::new(), String::new()) };
        let color = if color.is_empty() { "#1e3a8a".to_string() } else { color };
        let content = json!({"blocks": [], "meta": {"deps": [], "tables": []}, "folder": {"color": color, "processus": processus, "path": setting}});
        let id = insert_tracked(self.c, self.space, pid, &name, "dossier", &content, self.author)?;
        self.created += 1;
        let f = (id, color, processus);
        self.known.insert(key(d), f.clone());
        Ok(Some(f))
    }
}

fn insert_tracked(c: &Connection, space: i64, parent: Option<i64>, title: &str, kind: &str, content: &Value, author: &str) -> rusqlite::Result<i64> {
    c.prepare_cached(&format!(
        "INSERT INTO pages(id, space_id, parent_id, title, kind, content, created_by, updated_by, position) VALUES ({NEXT_PAGE_ID}, ?1, ?2, ?3, ?6, ?4, ?5, ?5, (SELECT COALESCE(MAX(position),0)+1 FROM pages WHERE space_id IS ?1 AND parent_id IS ?2))"
    ))?.execute(params![space, parent, title, content.to_string(), author, kind])?;
    Ok(c.last_insert_rowid())
}

/// Crée les dossiers et documents SilverDoc de chemins (relatifs à `root`) présents sur le disque.
fn adopt_paths(c: &Connection, space: i64, root: &FsPath, lay: &Layout, dirs: &[String], files: &[String], author: &str) -> R<(usize, usize)> {
    let mut folders = Folders { c, space, root, author, known: lay.known(), created: 0 };
    // Un même fichier n'est rattaché qu'une fois (doublons de la requête ou fichier déjà suivi)
    let mut tracked: HashSet<String> = lay.items.values().filter_map(|i| lay.file(i)).map(|f| key(&f)).collect();
    let mut dirs = dirs.to_vec();
    dirs.sort();
    dirs.dedup();
    for r in &dirs {
        let d = root.join(r);
        if d.is_dir() && d.starts_with(root) { folders.get(&d)?; }
    }
    let mut docs = 0;
    for r in files {
        let f = root.join(r);
        if !f.is_file() || !f.starts_with(root) || !tracked.insert(key(&f)) { continue; }
        let parent = match f.parent() { Some(p) => folders.get(p)?.map(|x| x.0), None => None };
        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let title = f.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| name.clone());
        let id = insert_tracked(c, space, parent, &title, "fichier", &json!({"blocks": [], "meta": {"deps": [], "tables": []}, "file": {"name": name}}), author)?;
        refresh_file(c, id, &f);
        docs += 1;
    }
    Ok((folders.created, docs))
}

/// Dossiers et documents renommés ou déplacés dans Teams : la page garde sa fiche, ses versions et ses liens,
/// seul l'emplacement change. Un élément n'est reconnu que s'il n'y a aucun doute (un seul candidat).
fn follow_renames(c: &Connection, space: i64, root: &FsPath, disk: &Disk, mut lay: Layout, author: &str) -> R<(usize, Layout)> {
    let mut found = 0;
    // Dossiers : le nouveau contient au moins la moitié de ce que contenait l'ancien. Les parents d'abord,
    // puis l'espace est relu : le contenu d'un dossier renommé retrouve sa place avec lui.
    loop {
        let (new_dirs, _) = disk.orphans(c, space, root, &lay);
        if new_dirs.is_empty() { break; }
        let mut gone: Vec<(PathBuf, i64)> = lay.folders().filter_map(|(id, d)| Some((d?, id))).filter(|(d, id)| d.starts_with(root) && !d.exists() && !FsPath::new(&lay.items[id].setting).is_absolute()).collect();
        gone.sort();
        let names = |paths: &mut dyn Iterator<Item = &PathBuf>, dir: &FsPath| -> HashSet<String> {
            paths.filter(|p| p.parent() == Some(dir)).filter_map(|p| Some(key(FsPath::new(p.file_name()?)))).collect()
        };
        let hit = gone.into_iter().find_map(|(dir, id)| {
            let known: Vec<PathBuf> = lay.items.iter().filter(|(_, i)| i.parent == Some(id)).filter_map(|(k, i)| if i.kind == "dossier" { lay.container(Some(*k), 0) } else { lay.file(i) }).collect();
            let known = names(&mut known.iter(), &dir);
            if known.is_empty() { return None; }
            let mut same: Vec<(usize, &PathBuf)> = new_dirs.iter().map(|d| {
                let inside = names(&mut disk.dirs.iter().chain(disk.files.iter().map(|f| &f.path)), d);
                (known.intersection(&inside).count(), *d)
            }).filter(|(n, _)| n * 2 >= known.len() && *n > 0).collect();
            same.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
            match same[..] { [(_, d)] => Some((id, dir, d.clone())), [(a, d), (b, _), ..] if a > b => Some((id, dir, d.clone())), _ => None }
        });
        let Some((id, old, new)) = hit else { break };
        relocate(c, space, root, &lay, id, &old, &new, author)?;
        found += 1;
        lay = Layout::load(c, space)?;
    }
    // Documents : numéro de page écrit par SilverDoc dans le fichier Word, sinon même taille et même date
    let gone: Vec<(i64, PathBuf)> = lay.items.iter().filter_map(|(id, i)| Some((*id, lay.file(i)?))).filter(|(_, p)| p.starts_with(root) && !p.exists()).collect();
    if gone.is_empty() { return Ok((found, lay)); }
    let (_, new_files) = disk.orphans(c, space, root, &lay);
    let marks: Vec<Option<i64>> = new_files.iter().map(|f| {
        if f.online || !is_docx(&f.path) { return None; }
        docx_page_id(&std::fs::read(&f.path).ok()?)
    }).collect();
    let mut used = HashSet::new();
    for (id, old) in &gone {
        let it = &lay.items[id];
        let alone = |ok: &dyn Fn(usize) -> bool| -> Option<usize> {
            let mut m = (0..new_files.len()).filter(|i| ok(*i));
            m.next().filter(|_| m.next().is_none())
        };
        let twin = |a: &Item, f: &DiskFile| f.mtime != 0 && f.size != 0 && f.mtime == a.mtime && f.size == a.size && f.path.extension().map(|e| e.to_ascii_lowercase()) == FsPath::new(&a.name).extension().map(|e| e.to_ascii_lowercase());
        let hit = alone(&|i| marks[i] == Some(*id)).or_else(|| {
            // Deux documents disparus aux mêmes taille et date ne se distinguent pas
            if gone.iter().filter(|(o, _)| lay.items[o].mtime == it.mtime && lay.items[o].size == it.size).count() > 1 { return None; }
            alone(&|i| marks[i].is_none() && twin(it, new_files[i]))
        });
        let Some(i) = hit.filter(|i| used.insert(*i)) else { continue };
        relocate(c, space, root, &lay, *id, old, &new_files[i].path, author)?;
        found += 1;
    }
    if found > 0 { lay = Layout::load(c, space)?; }
    Ok((found, lay))
}

/// Numéro de page écrit par SilverDoc dans les propriétés d'un document Word.
fn docx_page_id(data: &[u8]) -> Option<i64> {
    let xml = read_zip_entry(data, "docProps/custom.xml")?;
    let at = xml.find("name=\"SD_PageId\"")?;
    tag_text(&xml[at..], "vt:lpwstr")?.parse().ok()
}

/// Suit un élément renommé ou déplacé de `old` vers `new` en dehors de SilverDoc.
#[allow(clippy::too_many_arguments)]
fn relocate(c: &Connection, space: i64, root: &FsPath, lay: &Layout, id: i64, old: &FsPath, new: &FsPath, author: &str) -> R<()> {
    let text = |x: Option<&std::ffi::OsStr>| x.map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(mut n) = node(c, id) else { return Ok(()) };
    let folder = n.kind == "dossier";
    let (was, now) = if folder { (text(old.file_name()), text(new.file_name())) } else { (text(old.file_stem()), text(new.file_stem())) };
    // Un titre choisi dans SilverDoc, différent du nom sur le disque, est gardé
    let title = if safe_name(&n.title) == was { now.clone() } else { n.title.clone() };
    if folder { n.content["folder"]["path"] = json!(if safe_name(&title) == now { "" } else { now.as_str() }); } else { n.content["file"]["name"] = json!(text(new.file_name())); }
    if old.parent() != new.parent() {
        let known = lay.known();
        let parent = match new.parent() { Some(p) => Folders { c, space, root, author, known, created: 0 }.get(p)?.map(|f| f.0), None => None };
        c.execute("UPDATE pages SET parent_id=?1, position=(SELECT COALESCE(MAX(position),0)+1 FROM pages WHERE space_id=?3 AND parent_id IS ?1) WHERE id=?2", params![parent, id, space])?;
    }
    c.execute("UPDATE pages SET title=?1, content=?2 WHERE id=?3", params![title, n.content.to_string(), id])?;
    crate::log_line(&format!("Teams : « {} » suivi vers « {} » (espace {space})", rel(root, old), rel(root, new)));
    Ok(())
}

/// Intègre directement les dossiers et documents créés à la main dans Teams / OneDrive (hors éléments
/// écartés avec « Ignorer » ou supprimés dans SilverDoc). Renvoie le nombre d'ajouts et l'espace à jour.
pub fn auto_adopt(c: &Connection, space: i64, disk: &Disk) -> R<(usize, Layout)> {
    let lay = Layout::load(c, space)?;
    let Some(root) = lay.root.as_ref().filter(|_| disk.ok) else { return Ok((0, lay)) };
    let (dirs, files) = disk.orphans(c, space, root, &lay);
    if dirs.is_empty() && files.is_empty() { return Ok((0, lay)); }
    let author = author_of(&files);
    let root = root.clone();
    let (moved, lay) = atomic(c, || follow_renames(c, space, &root, disk, lay, &author))?;
    let (dirs, files) = if moved > 0 { disk.orphans(c, space, &root, &lay) } else { (dirs, files) };
    if dirs.is_empty() && files.is_empty() { return Ok((moved, lay)); }
    let (dirs, files): (Vec<_>, Vec<_>) = (dirs.iter().map(|d| rel(&root, d)).collect(), files.iter().map(|f| rel(&root, &f.path)).collect());
    let (a, b) = atomic(c, || adopt_paths(c, space, &root, &lay, &dirs, &files, &author))?;
    if a + b == 0 { return Ok((moved, lay)); }
    crate::log_line(&format!("Teams : {a} dossier(s) et {b} document(s) intégrés dans l'espace {space}"));
    Ok((moved + a + b, Layout::load(c, space)?))
}

/// Auteur des nouveautés : celui du premier document Word lisible, sinon « Teams ».
fn author_of(files: &[&DiskFile]) -> String {
    files.iter().filter(|f| !f.online && is_docx(&f.path)).find_map(|f| std::fs::read(&f.path).ok().map(|d| docx_last_author(&d)).filter(|a| !a.is_empty())).unwrap_or_else(|| "Teams".to_string())
}

/// Avant la suppression d'un dossier ou d'un document dans SilverDoc : son contenu suit sur le disque,
/// et l'élément, qui reste dans Teams (rien n'est jamais supprimé du disque), n'est plus réintégré.
pub fn before_delete(c: &Connection, id: i64) -> Result<(), String> {
    let Some(n) = node(c, id) else { return Ok(()) };
    let Some(root) = space_root(c, n.space) else { return Ok(()) };
    let ids = |sql: &str| -> Vec<i64> { c.prepare(sql).and_then(|mut st| st.query_map([id], |r| r.get(0))?.collect()).unwrap_or_default() };
    let place = |id: i64| place(c, id);
    let mut gone = vec![place(id)];
    if n.kind == "dossier" {
        // Les pages du dossier remontent d'un niveau : leurs fichiers et sous-dossiers aussi
        let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
        for k in ids("SELECT id FROM pages WHERE parent_id=?1") {
            let (b, from) = (before_change(c, k), place(k));
            let _ = c.execute("UPDATE pages SET parent_id=?1 WHERE id=?2", params![n.parent, k]);
            if let Err(e) = after_change(c, k, b) {
                // Un fichier est ouvert : ce qui a déjà été déplacé revient à sa place
                for (from, to) in moved.iter().rev() { let _ = std::fs::rename(to, from); }
                return Err(e);
            }
            if let (Some(a), Some(b)) = (from, place(k)) { if a != b && !a.exists() { moved.push((a, b)); } }
            let _ = c.execute("UPDATE pages SET parent_id=?1 WHERE id=?2", [id, k]);
        }
    } else {
        // Les sous-pages sont supprimées avec la page : leurs documents ne doivent pas revenir
        gone.extend(ids("WITH RECURSIVE sub(id) AS (SELECT id FROM pages WHERE parent_id=?1 UNION ALL SELECT p.id FROM pages p JOIN sub ON p.parent_id=sub.id) SELECT id FROM sub").into_iter().map(place));
    }
    let rels: Vec<String> = gone.into_iter().flatten().filter(|p| p.exists() && p.starts_with(&root) && p != &root).map(|p| rel(&root, &p)).collect();
    if !rels.is_empty() { add_ignored(c, n.space, &rels); }
    Ok(())
}

/// Emplacement d'un dossier ou d'un document sur le disque.
pub fn place(c: &Connection, id: i64) -> Option<PathBuf> { folder_dir(c, id).or_else(|| file_path(c, id)) }

/// Élément sorti de la corbeille : il n'est plus écarté, et rejoint sa place si son dossier a changé entre-temps.
pub fn restored(c: &Connection, id: i64, old: Option<&str>) -> Result<(), String> {
    let (Some(n), Some(old)) = (node(c, id), old.map(PathBuf::from)) else { return Ok(()) };
    let Some(root) = space_root(c, n.space) else { return Ok(()) };
    let mut l = ignored_list(c, n.space);
    if l.remove(&rel(&root, &old)) { save_ignored(c, n.space, l); }
    let setting = n.content["folder"]["path"].as_str().unwrap_or("").to_string();
    after_change(c, id, Some(Before { kind: n.kind, path: Some(old), setting }))
}

async fn seen(State(s): State<AppState>, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    mark_seen(&c, id);
    Ok(Json(json!({"ok": true})))
}

async fn seen_all(State(s): State<AppState>, Path(space): Path<i64>) -> R<Json<Value>> {
    let c = s.db.lock().unwrap();
    let ids: Vec<i64> = c.prepare("SELECT id FROM pages WHERE space_id=?1 AND kind='fichier'")?.query_map([space], |r| r.get(0))?.collect::<Result<_, _>>()?;
    atomic(&c, || { for id in ids { mark_seen(&c, id); } Ok(()) })?;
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
    /// PDF déjà présent : « replace » le remplace, « both » garde les deux ; sinon la question est posée
    #[serde(default)]
    mode: String,
}

/// Réponse quand le fichier à écrire existe déjà : l'interface demande quoi faire.
pub fn already_there(p: &FsPath) -> Value {
    json!({"exists": p.to_string_lossy(), "mtime": std::fs::metadata(p).map(|m| mtime_of(&m)).unwrap_or(0)})
}

/// PDF d'un document Word, enregistré à côté du document ou dans le dossier choisi.
async fn file_pdf(State(s): State<AppState>, Path(id): Path<i64>, Json(b): Json<PdfIn>) -> R<Json<Value>> {
    let src = { let c = s.db.lock().unwrap(); file_path(&c, id) }.ok_or_else(|| bad("Pas de fichier pour ce document"))?;
    if !src.is_file() { return Err(bad("Fichier introuvable")); }
    let dir = if b.dir.trim().is_empty() { src.parent().map(|p| p.to_path_buf()).ok_or_else(|| bad("Dossier introuvable"))? } else { PathBuf::from(b.dir.trim()) };
    if !dir.is_dir() { return Err(bad("Dossier de destination introuvable")); }
    let stem = src.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "document".into());
    let mut out = dir.join(format!("{stem}.pdf"));
    if out.exists() {
        match b.mode.as_str() { "replace" => {}, "both" => out = dir.join(free_name(&dir, &stem, "pdf")), _ => return Ok(Json(already_there(&out))) }
    }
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
    let name = free_name(&dir, &safe_name(&title), "docx");
    // Tout ou rien : si le fichier ne peut pas être écrit, la page n'est pas créée
    let tx = c.unchecked_transaction()?;
    let id = insert_tracked(&c, b.space_id, b.parent_id, &title, "fichier", &json!({"blocks": blocks, "meta": {"deps": [], "tables": []}, "file": {"name": name}}), &author)?;
    // Fiche : celle du modèle (type de document…) puis les choix de l'assistant
    let mut fiche = json!({});
    for k in ["type_doc", "classification", "nature", "destination", "sous_nature", "dossier_cible"] {
        if let Some(v) = model_doc[k].as_str().filter(|v| !v.is_empty()) { fiche[k] = json!(v); }
    }
    if let Some(o) = b.doc.as_object() { for (k, v) in o { fiche[k] = v.clone(); } }
    fiche["statut"] = json!(fiche["statut"].as_str().filter(|s| !s.is_empty()).unwrap_or("Brouillon"));
    crate::doc::merge_doc(&c, id, &fiche)?;
    let data = crate::export::build_docx_page(&c, id)?;
    let data = set_core_author(&data, &author).unwrap_or(data);
    let path = dir.join(&name);
    write_whole(&path, &data).map_err(|e| bad(format!("Écriture de {} impossible : {e}", path.display())))?;
    // Le fichier fait foi : la structure du modèle n'est plus gardée dans la page
    let mut content = node(&c, id).map(|n| n.content).unwrap_or(json!({}));
    content["blocks"] = json!([]);
    c.execute("UPDATE pages SET content=?1 WHERE id=?2", params![content.to_string(), id])?;
    refresh_file(&c, id, &path);
    mark_seen(&c, id);
    tx.commit()?;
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
    fn renamed_in_teams_keeps_the_sheet() {
        let root = tmp("renomme");
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        c.execute("INSERT INTO spaces(id, name, meta) VALUES (1, 'P', ?1)", [json!({"type": "projet", "root": root.to_string_lossy()}).to_string()]).unwrap();
        let old = |f: &str, days: u64| std::fs::File::options().write(true).open(root.join(f)).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(86400 * days)).unwrap();
        std::fs::create_dir_all(root.join("Copil/Archives")).unwrap();
        for (f, d) in [("Copil/CR 1.txt", 1), ("Copil/CR 2.txt", 2), ("Copil/Archives/Vieux.txt", 3), ("Plan.txt", 4)] { std::fs::write(root.join(f), f).unwrap(); old(f, d); }
        let look = || auto_adopt(&c, 1, &Disk::read(&root)).unwrap().0;
        assert_eq!(look(), 6);
        let id = |t: &str| c.query_row("SELECT id FROM pages WHERE title=?1", [t], |r| r.get::<_, i64>(0)).unwrap();
        let (copil, cr1, vieux, plan) = (id("Copil"), id("CR 1"), id("Vieux"), id("Plan"));
        let count = || c.query_row("SELECT COUNT(*) FROM pages", [], |r| r.get::<_, i64>(0)).unwrap();
        // Document renommé, puis déplacé
        std::fs::rename(root.join("Plan.txt"), root.join("Planning.txt")).unwrap();
        assert_eq!((look(), count(), id("Planning")), (1, 6, plan));
        std::fs::rename(root.join("Planning.txt"), root.join("Copil/Archives/Planning.txt")).unwrap();
        assert_eq!((look(), count()), (1, 6));
        assert_eq!(file_path(&c, plan).unwrap(), root.join("Copil/Archives/Planning.txt"));
        // Dossier renommé : tout ce qu'il contient suit, même un document renommé en même temps
        std::fs::rename(root.join("Copil"), root.join("Comité : pilotage")).unwrap_or_else(|_| std::fs::rename(root.join("Copil"), root.join("Comité pilotage")).unwrap());
        let dir = if root.join("Comité pilotage").is_dir() { "Comité pilotage" } else { "Comité : pilotage" };
        std::fs::rename(root.join(dir).join("CR 1.txt"), root.join(dir).join("CR 01.txt")).unwrap();
        assert_eq!((look(), count(), id(dir), id("CR 01")), (2, 6, copil, cr1));
        assert!(file_path(&c, vieux).unwrap().is_file() && folder_dir(&c, copil).unwrap().is_dir());
        // Dossier déplacé dans un nouveau dossier
        std::fs::create_dir(root.join("2026")).unwrap();
        std::fs::rename(root.join(dir), root.join("2026").join(dir)).unwrap();
        look();
        assert_eq!((count(), c.query_row("SELECT parent_id FROM pages WHERE id=?1", [copil], |r| r.get::<_, i64>(0)).unwrap()), (7, id("2026")));
        assert_eq!(look(), 0);
        // Deux fichiers identiques : aucun moyen de choisir, le nouveau est intégré à part
        std::fs::remove_file(root.join("2026").join(dir).join("CR 2.txt")).unwrap();
        for f in ["A.txt", "B.txt"] { std::fs::write(root.join(f), "Copil/CR 2.txt").unwrap(); old(f, 2); }
        look();
        assert_eq!(count(), 9);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn word_document_renamed_and_edited_is_recognised() {
        let root = tmp("renomme-word");
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        c.execute("INSERT INTO spaces(id, name, meta) VALUES (1, 'P', ?1)", [json!({"type": "projet", "root": root.to_string_lossy()}).to_string()]).unwrap();
        let id = insert_tracked(&c, 1, None, "Mon titre à moi", "fichier", &json!({"blocks": [], "file": {"name": "CR.docx"}}), "Nico").unwrap();
        std::fs::write(root.join("CR.docx"), crate::export::build_docx_page(&c, id).unwrap()).unwrap();
        refresh_file(&c, id, &root.join("CR.docx"));
        let data = rewrite_docx(&std::fs::read(root.join("CR.docx")).unwrap(), |n, x| (n == "word/document.xml").then(|| x.replace("</w:body>", "<w:p><w:r><w:t>ajout</w:t></w:r></w:p></w:body>"))).unwrap();
        std::fs::remove_file(root.join("CR.docx")).unwrap();
        std::fs::write(root.join("Compte-rendu.docx"), &data).unwrap();
        assert_eq!(auto_adopt(&c, 1, &Disk::read(&root)).unwrap().0, 1);
        assert_eq!(file_path(&c, id).unwrap(), root.join("Compte-rendu.docx"));
        assert_eq!(c.query_row("SELECT title FROM pages", [], |r| r.get::<_, String>(0)).unwrap(), "Mon titre à moi");
        // Une copie du document n'est pas prise pour l'original
        std::fs::copy(root.join("Compte-rendu.docx"), root.join("Copie.docx")).unwrap();
        auto_adopt(&c, 1, &Disk::read(&root)).unwrap();
        assert_eq!(c.query_row("SELECT COUNT(*) FROM pages", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        std::fs::remove_dir_all(&root).unwrap();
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
        after_change(&c, cible, b).unwrap();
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
        after_change(&c, id, b).unwrap();
        assert!(root.join("1 - Lancement/CR Copil 1.docx").is_file());
        // Fichiers et dossiers ajoutés par d'autres dans Teams : intégrés directement
        std::fs::create_dir_all(root.join("Divers/Sous")).unwrap();
        std::fs::write(root.join("Divers/Planning.xlsx"), b"x").unwrap();
        std::fs::write(root.join("1 - Lancement/~$ Copil 1.docx"), b"\x04Paul").unwrap();
        let v = scan(&c, sp, Some(&Disk::read(&root))).unwrap();
        assert!(v["orphan_dirs"].as_array().unwrap().is_empty() && v["orphan_files"].as_array().unwrap().is_empty(), "{v}");
        let divers: i64 = c.query_row("SELECT id FROM pages WHERE title='Divers' AND kind='dossier'", [], |r| r.get(0)).unwrap();
        let sous: Option<i64> = c.query_row("SELECT parent_id FROM pages WHERE title='Sous' AND kind='dossier'", [], |r| r.get(0)).unwrap();
        assert_eq!(sous, Some(divers));
        let planning = v["docs"].as_array().unwrap().iter().find(|d| d["name"] == "Planning.xlsx").expect("Planning intégré").clone();
        assert_eq!(planning["parent_id"], divers);
        let copil = v["docs"].as_array().unwrap().iter().find(|d| d["name"] == "CR Copil 1.docx").unwrap().clone();
        assert_eq!(copil["locked_by"], "Paul");
        // Supprimé dans SilverDoc : reste dans Teams mais n'est plus réintégré ; le contenu du dossier suit sur le disque
        before_delete(&c, divers).unwrap();
        c.execute("UPDATE pages SET parent_id=NULL WHERE parent_id=?1", [divers]).unwrap();
        c.execute("DELETE FROM pages WHERE id=?1", [divers]).unwrap();
        assert!(root.join("Planning.xlsx").is_file() && root.join("Sous").is_dir());
        assert_eq!(auto_adopt(&c, sp, &Disk::read(&root)).unwrap().0, 0);
        // Le même fichier demandé deux fois, ou déjà suivi, n'est rattaché qu'une fois
        std::fs::write(root.join("Doublon.docx"), b"x").unwrap();
        let twice = vec!["Doublon.docx".to_string(), "Doublon.docx".to_string()];
        assert_eq!(adopt_paths(&c, sp, &root, &Layout::load(&c, sp).unwrap(), &[], &twice, "Nico").unwrap().1, 1);
        assert_eq!(adopt_paths(&c, sp, &root, &Layout::load(&c, sp).unwrap(), &[], &twice, "Nico").unwrap().1, 0);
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

    /// Un fichier ouvert dans Word ou un nom déjà pris dans le dossier d'arrivée ne doit jamais faire perdre un document.
    #[test]
    fn moves_never_overwrite_nor_take_an_open_file() {
        let root = tmp("deplacer");
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        c.execute("INSERT INTO spaces(name, meta) VALUES ('P', ?1)", [json!({"type": "projet", "root": root.to_string_lossy()}).to_string()]).unwrap();
        let sp = c.last_insert_rowid();
        let add = |title: &str, kind: &str, parent: Option<i64>, content: Value| {
            c.execute("INSERT INTO pages(space_id, parent_id, title, kind, content) VALUES (?1,?2,?3,?4,?5)", params![sp, parent, title, kind, content.to_string()]).unwrap();
            c.last_insert_rowid()
        };
        let (a, b) = (add("A", "dossier", None, json!({})), add("B", "dossier", None, json!({})));
        let doc = add("Note", "fichier", Some(a), json!({"file": {"name": "Note.docx"}}));
        sync_dirs(&c, sp).unwrap();
        std::fs::write(root.join("A/Note.docx"), b"la mienne").unwrap();
        std::fs::write(root.join("B/Note.docx"), b"celle d'un autre").unwrap();
        let to = |parent: i64| {
            let before = before_change(&c, doc);
            c.execute("UPDATE pages SET parent_id=?1 WHERE id=?2", [parent, doc]).unwrap();
            after_change(&c, doc, before)
        };
        // Ouvert par quelqu'un : déplacement refusé, fichier en place
        std::fs::write(root.join("A/~$Note.docx"), b"\x04Paul").unwrap();
        assert!(to(b).is_err());
        assert_eq!(std::fs::read(root.join("A/Note.docx")).unwrap(), b"la mienne");
        std::fs::remove_file(root.join("A/~$Note.docx")).unwrap();
        c.execute("UPDATE pages SET parent_id=?1 WHERE id=?2", [a, doc]).unwrap();
        // Nom déjà pris : le document prend un autre nom, les deux contenus sont intacts
        to(b).unwrap();
        assert_eq!(std::fs::read(root.join("B/Note.docx")).unwrap(), b"celle d'un autre");
        assert_eq!(std::fs::read(file_path(&c, doc).unwrap()).unwrap(), b"la mienne");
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

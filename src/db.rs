//! Accès SQLite : schéma, migrations et helpers.
use rusqlite::{Connection, params};
use std::sync::{Arc, Mutex};

pub type Db = Arc<Mutex<Connection>>;

/// Version du schéma de la base. À incrémenter à chaque ajout dans `MIGRATIONS`.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// Migrations successives : la n-ième fait passer la base de la version n-1 à n.
/// Ne JAMAIS modifier une migration publiée : en ajouter une nouvelle à la fin.
const MIGRATIONS: &[&str] = &[BASE_SCHEMA, V2_AUTEURS, V3_MODULES, V4_SCHEMAS_PERSO, V5_FICHE_DOC];

/// v2 : auteurs (création, modification, révisions) et module de la page.
const V2_AUTEURS: &str = r#"
ALTER TABLE pages ADD COLUMN created_by TEXT NOT NULL DEFAULT '';
ALTER TABLE pages ADD COLUMN updated_by TEXT NOT NULL DEFAULT '';
ALTER TABLE pages ADD COLUMN module TEXT NOT NULL DEFAULT '';
ALTER TABLE page_revisions ADD COLUMN author TEXT NOT NULL DEFAULT '';
ALTER TABLE page_revisions ADD COLUMN version_at TEXT NOT NULL DEFAULT '';
"#;

/// v3 : modules (domaines d'utilisation) d'une base de données : ordre d'affichage,
/// et vue enregistrée par module (tables ajoutées depuis d'autres modules, positions).
const V3_MODULES: &str = r#"
CREATE TABLE IF NOT EXISTS db_modules (
  db_id INTEGER NOT NULL REFERENCES dbs(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  color TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  position INTEGER NOT NULL DEFAULT 0,
  view TEXT NOT NULL DEFAULT '',
  PRIMARY KEY(db_id, name)
);
"#;

/// v4 : schémas personnalisés (vues composées à la main, rangées avec les modules).
const V4_SCHEMAS_PERSO: &str = r#"
ALTER TABLE db_modules ADD COLUMN custom INTEGER NOT NULL DEFAULT 0;
"#;

/// v5 : fiche document des pages (destination, type, valideur, classification, version, historique)
/// et réglages d'un espace (type documentation / projet, site, nature).
const V5_FICHE_DOC: &str = r#"
ALTER TABLE pages ADD COLUMN doc TEXT NOT NULL DEFAULT '{}';
ALTER TABLE spaces ADD COLUMN meta TEXT NOT NULL DEFAULT '{}';
"#;

/// Ouvre (ou crée) la base. Avant toute migration d'une base existante, une copie
/// complète est faite dans `backups/` à côté du fichier.
/// Forme de recherche d'un texte : minuscules, sans accents (« Désignation » → « designation »).
/// Un caractère donne toujours un caractère : les positions restent alignées sur le texte d'origine.
pub fn fold(s: &str) -> String {
    s.chars().map(fold_char).collect()
}

pub fn fold_char(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' | 'æ' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' | 'ì' => 'i',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'œ' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ç' => 'c', 'ñ' => 'n', 'ÿ' | 'ý' => 'y',
        '\u{2019}' => '\'',
        _ => c,
    }
}

/// Fonction SQL fold(texte) : recherches insensibles à la casse et aux accents.
pub fn register_functions(conn: &Connection) -> rusqlite::Result<()> {
    use rusqlite::functions::FunctionFlags;
    conn.create_scalar_function("fold", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        Ok(match ctx.get_raw(0) {
            rusqlite::types::ValueRef::Text(t) => fold(&String::from_utf8_lossy(t)),
            rusqlite::types::ValueRef::Null => String::new(),
            v => fold(&format!("{v:?}")),
        })
    })
}

pub fn open(path: &str) -> anyhow::Result<Db> {
    let existed = std::path::Path::new(path).exists();
    let conn = Connection::open(path)?;
    register_functions(&conn)?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    let mut v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    // Bases créées avant le versionnage : elles ont déjà le schéma 1.
    if v == 0 && existed && has_table(&conn, "pages")? {
        conn.execute_batch("PRAGMA user_version=1")?;
        v = 1;
    }
    if v > SCHEMA_VERSION {
        anyhow::bail!(
            "Cette base ({path}) a été créée par une version plus récente de SilverDoc (schéma v{v}, ce programme gère v{SCHEMA_VERSION}). Installez la dernière version ; la base n'a pas été modifiée."
        );
    }
    if existed && has_table(&conn, "pages")? {
        let reason = if v < SCHEMA_VERSION { format!("avant-migration-v{v}-vers-v{SCHEMA_VERSION}") } else { "demarrage".into() };
        match backup(&conn, path, &reason) {
            Ok(f) => crate::say!("Sauvegarde : {f}"),
            Err(e) if v < SCHEMA_VERSION => anyhow::bail!("Sauvegarde impossible avant migration, arrêt par sécurité : {e}"),
            Err(e) => crate::say!("Attention, sauvegarde de démarrage impossible : {e}"),
        }
    }
    migrate_from(&conn, v)?;
    Ok(Arc::new(Mutex::new(conn)))
}

/// Met à niveau une copie à restaurer, avant de s'en servir (contrôle de version puis migrations).
pub fn preparer(conn: &Connection) -> anyhow::Result<()> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if !has_table(conn, "pages")? || v == 0 { anyhow::bail!("Ce fichier n'est pas une base SilverDoc"); }
    if v > SCHEMA_VERSION { anyhow::bail!("Cette sauvegarde vient d'une version plus récente de SilverDoc : installez d'abord la dernière version"); }
    register_functions(conn)?;
    migrate_from(conn, v)
}

fn has_table(conn: &Connection, name: &str) -> anyhow::Result<bool> {
    Ok(conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1", [name], |r| r.get::<_, i64>(0))? > 0)
}

/// Copie cohérente de la base (VACUUM INTO) dans `backups/`, en gardant les 20 plus récentes.
pub fn backup(conn: &Connection, db_path: &str, reason: &str) -> anyhow::Result<String> {
    let p = std::path::Path::new(db_path);
    let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")).join("backups");
    std::fs::create_dir_all(&dir)?;
    let stamp: String = conn.query_row("SELECT strftime('%Y-%m-%d_%H-%M-%S','now','localtime')", [], |r| r.get(0))?;
    let file = dir.join(format!("silverdoc_{stamp}_{reason}.db"));
    conn.execute("VACUUM INTO ?1", [file.to_string_lossy().to_string()])?;
    // Rotation : on garde les 20 dernières sauvegardes « démarrage » et les 20 dernières « avant-import »
    // (celles d'avant migration ou mise à jour sont toutes gardées).
    for kind in ["_demarrage.db", "_avant-import.db"] {
        let mut olds: Vec<_> = std::fs::read_dir(&dir)?.filter_map(|e| e.ok()).map(|e| e.path())
            .filter(|f| f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(kind))).collect();
        olds.sort();
        while olds.len() > 20 { let _ = std::fs::remove_file(olds.remove(0)); }
    }
    Ok(file.display().to_string())
}

fn migrate_from(conn: &Connection, from: i64) -> anyhow::Result<()> {
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(from as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.execute_batch(&format!("PRAGMA user_version={}", i + 1))?;
        tx.commit()?;
    }
    Ok(())
}

#[allow(dead_code)]
pub fn open_memory() -> anyhow::Result<Db> {
    let conn = Connection::open_in_memory()?;
    register_functions(&conn)?;
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    migrate_from(&conn, 0)?;
    Ok(Arc::new(Mutex::new(conn)))
}

const BASE_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS spaces (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  color TEXT NOT NULL DEFAULT '#6366f1',
  position INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS pages (
  id INTEGER PRIMARY KEY,
  space_id INTEGER REFERENCES spaces(id) ON DELETE CASCADE,
  parent_id INTEGER REFERENCES pages(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'libre',
  code TEXT NOT NULL DEFAULT '',
  summary TEXT NOT NULL DEFAULT '',
  content TEXT NOT NULL DEFAULT '{"blocks":[],"meta":{"deps":[],"tables":[]}}',
  is_template INTEGER NOT NULL DEFAULT 0,
  template_id INTEGER,
  position INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL DEFAULT (datetime('now')),
  updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS pages_kind_code ON pages(kind, code);
CREATE INDEX IF NOT EXISTS pages_space ON pages(space_id, parent_id);
CREATE TABLE IF NOT EXISTS page_revisions (
  id INTEGER PRIMARY KEY,
  page_id INTEGER NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  content TEXT NOT NULL,
  created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
-- Références sortantes d'une page (recalculées à chaque enregistrement)
CREATE TABLE IF NOT EXISTS page_refs (
  page_id INTEGER NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,      -- ve | param | menu | prog | ecran | page | table
  target TEXT NOT NULL,    -- code de la page cible, ou TABLE / TABLE.COLONNE
  usage TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS page_refs_target ON page_refs(kind, target);
CREATE TABLE IF NOT EXISTS images (
  id INTEGER PRIMARY KEY,
  mime TEXT NOT NULL,
  data BLOB NOT NULL,
  width INTEGER NOT NULL DEFAULT 0,
  height INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE IF NOT EXISTS dbs (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  description TEXT NOT NULL DEFAULT '',
  engine TEXT NOT NULL DEFAULT '',
  imported_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE IF NOT EXISTS db_tables (
  id INTEGER PRIMARY KEY,
  db_id INTEGER NOT NULL REFERENCES dbs(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  schema_name TEXT NOT NULL DEFAULT '',
  label TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  module TEXT NOT NULL DEFAULT '',
  color TEXT NOT NULL DEFAULT '',
  x REAL, y REAL,
  UNIQUE(db_id, name)
);
CREATE TABLE IF NOT EXISTS db_columns (
  id INTEGER PRIMARY KEY,
  table_id INTEGER NOT NULL REFERENCES db_tables(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  data_type TEXT NOT NULL DEFAULT '',
  nullable INTEGER NOT NULL DEFAULT 1,
  pk INTEGER NOT NULL DEFAULT 0,
  label TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  position INTEGER NOT NULL DEFAULT 0,
  UNIQUE(table_id, name)
);
CREATE TABLE IF NOT EXISTS db_relations (
  id INTEGER PRIMARY KEY,
  db_id INTEGER NOT NULL REFERENCES dbs(id) ON DELETE CASCADE,
  name TEXT NOT NULL DEFAULT '',
  from_table TEXT NOT NULL,
  from_columns TEXT NOT NULL,   -- JSON array
  to_table TEXT NOT NULL,
  to_columns TEXT NOT NULL,     -- JSON array
  kind TEXT NOT NULL DEFAULT 'fk', -- fk (déclarée) | logique (documentée)
  cardinality TEXT NOT NULL DEFAULT 'n-1',
  description TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
"#;

/// Insère les templates et l'espace d'accueil si la base est vide.
pub fn seed(conn: &Connection) -> anyhow::Result<()> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM pages WHERE is_template=1", [], |r| r.get(0))?;
    if n == 0 {
        for (title, kind, content) in crate::templates::builtin() {
            conn.execute(
                "INSERT INTO pages(title, kind, content, is_template) VALUES (?1, ?2, ?3, 1)",
                params![title, kind, content.to_string()],
            )?;
        }
    }
    crate::fichiers::seed_models(conn)?;
    let s: i64 = conn.query_row("SELECT COUNT(*) FROM spaces", [], |r| r.get(0))?;
    if s == 0 {
        conn.execute(
            "INSERT INTO spaces(name, description, color, position) VALUES ('SilverCS', 'Documentation fonctionnelle et technique de l''ERP', '#2563eb', 0)",
            [],
        )?;
        let space = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO pages(space_id, title, kind, content, position) VALUES (?1, 'Bienvenue', 'libre', ?2, 0)",
            params![space, crate::templates::welcome().to_string()],
        )?;
    }
    Ok(())
}

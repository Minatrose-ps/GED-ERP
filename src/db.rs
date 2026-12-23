//! Accès SQLite : schéma, migrations et helpers.
use rusqlite::{Connection, params};
use std::convert::Infallible;
use std::sync::{Arc, Mutex, MutexGuard};

/// Base ouverte, partagée par toutes les requêtes. Une seule connexion écrit ; les traitements
/// longs en lecture (exports) prennent leur propre connexion avec `reader`, sans bloquer l'interface.
#[derive(Clone)]
pub struct Db { conn: Arc<Mutex<Connection>>, path: Arc<str> }

impl Db {
    fn new(conn: Connection, path: &str) -> Db { Db { conn: Arc::new(Mutex::new(conn)), path: path.into() } }

    /// Accès exclusif à la base. Si une requête précédente s'est arrêtée sur une erreur interne,
    /// sa transaction inachevée est annulée et la base reste utilisable.
    pub fn lock(&self) -> Result<MutexGuard<'_, Connection>, Infallible> {
        let g = self.conn.lock().unwrap_or_else(|e| { self.conn.clear_poison(); e.into_inner() });
        if !g.is_autocommit() { let _ = g.execute_batch("ROLLBACK"); }
        Ok(g)
    }

    /// Connexion supplémentaire en lecture seule (le mode WAL permet de lire pendant une écriture).
    pub fn reader(&self) -> anyhow::Result<Connection> {
        let c = Connection::open_with_flags(&*self.path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        setup(&c)?;
        Ok(c)
    }
}

/// Identifiant d'une nouvelle page (fragment SQL) : celui d'une page supprimée n'est jamais redonné,
/// sinon un ancien lien `[[page:12]]` ouvrirait une autre page.
pub const NEXT_PAGE_ID: &str = "(SELECT MAX(COALESCE((SELECT MAX(id) FROM pages),0), COALESCE((SELECT CAST(value AS INTEGER) FROM settings WHERE key='max_page_id'),0))+1)";

/// À appeler avant de supprimer des pages : retient le plus grand identifiant déjà donné.
pub fn keep_page_ids(c: &Connection) -> rusqlite::Result<()> {
    c.execute("INSERT INTO settings(key, value) SELECT 'max_page_id', CAST(MAX(id) AS TEXT) FROM pages WHERE true HAVING MAX(id) IS NOT NULL
               ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE CAST(excluded.value AS INTEGER) > CAST(settings.value AS INTEGER)", [])?;
    Ok(())
}

/// Version du schéma de la base. À incrémenter à chaque ajout dans `MIGRATIONS`.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// Migrations successives : la n-ième fait passer la base de la version n-1 à n.
/// Ne JAMAIS modifier une migration publiée : en ajouter une nouvelle à la fin.
const MIGRATIONS: &[&str] = &[BASE_SCHEMA, V2_AUTEURS, V3_MODULES, V4_SCHEMAS_PERSO, V5_FICHE_DOC, V6_CORBEILLE_COMPTES];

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

/// v6 : corbeille, brouillons, numéro de version des pages (alerte de modification simultanée), comptes.
const V6_CORBEILLE_COMPTES: &str = r#"
CREATE TABLE trash (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,             -- type de page, « dossier », « fichier », « espace » ou « base »
  title TEXT NOT NULL,
  space_id INTEGER,
  space_name TEXT NOT NULL DEFAULT '',
  pages INTEGER NOT NULL DEFAULT 0,
  deleted_by TEXT NOT NULL DEFAULT '',
  deleted_at TEXT NOT NULL DEFAULT (datetime('now')),
  payload TEXT NOT NULL           -- lignes supprimées, en JSON
);
CREATE TABLE drafts (
  page_id INTEGER NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
  user TEXT NOT NULL,
  base_rev INTEGER NOT NULL,
  data TEXT NOT NULL,
  saved_at TEXT NOT NULL DEFAULT (datetime('now')),
  PRIMARY KEY(page_id, user)
);
ALTER TABLE pages ADD COLUMN rev INTEGER NOT NULL DEFAULT 1;
CREATE TRIGGER pages_rev AFTER UPDATE OF title, kind, code, summary, content, module ON pages
WHEN new.kind<>'fichier' OR new.is_template=1
BEGIN UPDATE pages SET rev=rev+1 WHERE id=new.id; END;
CREATE TABLE users (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE COLLATE NOCASE,
  password TEXT NOT NULL,         -- empreinte argon2id
  role TEXT NOT NULL DEFAULT 'lecteur',
  active INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL DEFAULT (datetime('now')),
  last_login TEXT NOT NULL DEFAULT ''
);
CREATE TABLE sessions (
  token TEXT PRIMARY KEY,         -- empreinte du jeton : la base seule ne permet pas de se connecter
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  created_at TEXT NOT NULL DEFAULT (datetime('now')),
  seen_at TEXT NOT NULL DEFAULT (datetime('now'))
);
"#;

/// Forme de recherche d'un texte : minuscules, sans accents (« Désignation » → « designation »).
/// Un caractère donne toujours un caractère : les positions restent alignées sur le texte d'origine.
pub fn fold(s: &str) -> String {
    s.chars().map(fold_char).collect()
}

pub fn fold_char(c: char) -> char {
    if c.is_ascii() { return c.to_ascii_lowercase(); }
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

/// `needle` (déjà passé par `fold`) est-il dans `text`, sans tenir compte de la casse ni des accents ?
/// Parcourt le texte sans le recopier : c'est la recherche plein texte de toutes les pages.
pub fn contains_folded(text: &str, needle: &str) -> bool {
    let Some(first) = needle.chars().next() else { return true };
    let tail = &needle[first.len_utf8()..];
    let follows = |at: usize| {
        let mut rest = text[at..].chars();
        tail.chars().all(|n| rest.next().is_some_and(|c| fold_char(c) == n))
    };
    let bytes = text.as_bytes();
    let first_ascii = u8::try_from(first).ok().filter(u8::is_ascii);
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            i += 1;
            if first_ascii == Some(b.to_ascii_lowercase()) && follows(i) { return true; }
        } else {
            let c = text[i..].chars().next().unwrap_or_default();
            i += c.len_utf8();
            if fold_char(c) == first && follows(i) { return true; }
        }
    }
    false
}

/// Réglages communs à toutes les connexions.
fn setup(conn: &Connection) -> rusqlite::Result<()> {
    register_functions(conn)?;
    conn.set_prepared_statement_cache_capacity(128);
    // Écritures en WAL + synchronous=NORMAL : pas de corruption possible, bien moins d'attente disque
    conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL; PRAGMA busy_timeout=5000; PRAGMA cache_size=-32000; PRAGMA temp_store=MEMORY;")
}

/// Index de lecture, créés s'ils manquent. Ils ne changent pas les données : la version du schéma
/// reste la même et une version plus ancienne de SilverDoc ouvre toujours la base.
const INDEXES: &str = r#"
CREATE INDEX IF NOT EXISTS ix_refs_page ON page_refs(page_id);
CREATE INDEX IF NOT EXISTS ix_refs_target ON page_refs(kind, target COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS ix_pages_parent ON pages(parent_id);
CREATE INDEX IF NOT EXISTS ix_pages_code ON pages(kind, code COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS ix_pages_code_any ON pages(code COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS ix_pages_title ON pages(title COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS ix_pages_tree ON pages(space_id, is_template, position, title, parent_id, kind, code);
CREATE INDEX IF NOT EXISTS ix_revisions_page ON page_revisions(page_id);
CREATE INDEX IF NOT EXISTS ix_tables_name ON db_tables(name COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS ix_relations_from ON db_relations(db_id, from_table);
"#;

/// Fonctions SQL fold(texte) et has(texte, recherche déjà passée par fold) : recherches insensibles à la casse et aux accents.
pub fn register_functions(conn: &Connection) -> rusqlite::Result<()> {
    use rusqlite::functions::FunctionFlags;
    conn.create_scalar_function("fold", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        Ok(match ctx.get_raw(0) {
            rusqlite::types::ValueRef::Text(t) => fold(&String::from_utf8_lossy(t)),
            rusqlite::types::ValueRef::Null => String::new(),
            v => fold(&format!("{v:?}")),
        })
    })?;
    conn.create_scalar_function("has", 2, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        Ok(match (ctx.get_raw(0), ctx.get_raw(1)) {
            (rusqlite::types::ValueRef::Text(t), rusqlite::types::ValueRef::Text(n)) => match (std::str::from_utf8(t), std::str::from_utf8(n)) {
                (Ok(t), Ok(n)) => contains_folded(t, n),
                _ => contains_folded(&String::from_utf8_lossy(t), &String::from_utf8_lossy(n)),
            },
            _ => false,
        })
    })
}

/// Ouvre (ou crée) la base. Avant toute migration d'une base existante, une copie
/// complète est faite dans `backups/` à côté du fichier.
pub fn open(path: &str) -> anyhow::Result<Db> {
    let existed = std::path::Path::new(path).exists();
    let unchanged = existed && backed_up(path);
    let conn = Connection::open(path)?;
    setup(&conn)?;
    conn.execute_batch("PRAGMA journal_mode=WAL;")?;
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
    let has_data = existed && has_table(&conn, "pages")?;
    if has_data && v < SCHEMA_VERSION {
        match backup(&conn, path, &format!("avant-migration-v{v}-vers-v{SCHEMA_VERSION}")) {
            Ok(f) => crate::say!("Sauvegarde : {f}"),
            Err(e) => anyhow::bail!("Sauvegarde impossible avant migration, arrêt par sécurité : {e}"),
        }
    }
    migrate_from(&conn, v)?;
    conn.execute_batch(INDEXES)?;
    let db = Db::new(conn, path);
    // Sauvegarde de démarrage en arrière-plan : la fenêtre s'ouvre sans attendre la copie.
    // Rien n'a changé depuis la dernière sauvegarde : inutile d'en refaire une (et d'en effacer une plus ancienne).
    if has_data && v == SCHEMA_VERSION && !unchanged {
        let (db, path) = (db.clone(), path.to_string());
        std::thread::spawn(move || match db.reader().and_then(|c| backup(&c, &path, "demarrage")) {
            Ok(f) => crate::say!("Sauvegarde : {f}"),
            Err(e) => crate::say!("Attention, sauvegarde de démarrage impossible : {e}"),
        });
    }
    Ok(db)
}

/// La dernière sauvegarde est-elle plus récente que la base (et son journal) ?
fn backed_up(path: &str) -> bool {
    let time = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let changed = [path.to_string(), format!("{path}-wal")].iter().filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() > 0)).filter_map(|p| time(p.as_ref())).max();
    let last = std::fs::read_dir(backup_dir(path)).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "db")).filter_map(|p| time(&p)).max();
    matches!((changed, last), (Some(c), Some(l)) if l > c)
}

fn backup_dir(db_path: &str) -> std::path::PathBuf {
    std::path::Path::new(db_path).parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")).join("backups")
}

/// Met à niveau une copie à restaurer, avant de s'en servir (contrôle de version puis migrations).
pub fn preparer(conn: &Connection) -> anyhow::Result<()> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if !has_table(conn, "pages")? || v == 0 { anyhow::bail!("Ce fichier n'est pas une base SilverDoc"); }
    if v > SCHEMA_VERSION { anyhow::bail!("Cette sauvegarde vient d'une version plus récente de SilverDoc : installez d'abord la dernière version"); }
    setup(conn)?;
    migrate_from(conn, v)?;
    Ok(conn.execute_batch(INDEXES)?)
}

fn has_table(conn: &Connection, name: &str) -> anyhow::Result<bool> {
    Ok(conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1", [name], |r| r.get::<_, i64>(0))? > 0)
}

/// Copie cohérente de la base (VACUUM INTO) dans `backups/`, en gardant les 20 plus récentes.
pub fn backup(conn: &Connection, db_path: &str, reason: &str) -> anyhow::Result<String> {
    let dir = backup_dir(db_path);
    std::fs::create_dir_all(&dir)?;
    let stamp: String = conn.query_row("SELECT strftime('%Y-%m-%d_%H-%M-%S','now','localtime')", [], |r| r.get(0))?;
    let file = dir.join(format!("silverdoc_{stamp}_{reason}.db"));
    // Copie sous un nom provisoire : une sauvegarde interrompue ne passe jamais pour une bonne sauvegarde
    let part = dir.join(format!("silverdoc_{stamp}_{reason}.tmp"));
    let _ = std::fs::remove_file(&part);
    if let Err(e) = conn.execute("VACUUM INTO ?1", [part.to_string_lossy().to_string()]) { let _ = std::fs::remove_file(&part); return Err(e.into()); }
    std::fs::rename(&part, &file)?;
    // Rotation : on garde les 20 dernières sauvegardes « démarrage » et les 20 dernières de chaque sorte (import, suppression, nettoyage)
    // (celles d'avant migration ou mise à jour sont toutes gardées).
    for kind in ["_demarrage.db", "_avant-import.db", "_avant-suppression.db", "_avant-nettoyage.db"] {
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
    setup(&conn)?;
    migrate_from(&conn, 0)?;
    conn.execute_batch(INDEXES)?;
    Ok(Db::new(conn, ":memory:"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_search() {
        assert!(contains_folded("Désignation de l’ARTICLE", &fold("DESIGNATION")));
        assert!(contains_folded("aaab", "aab") && contains_folded("x", "") && contains_folded("ÉÉÉcran", "eecran") && contains_folded("l’œuf→é", "→e") && !contains_folded("CLIXDEV", "cli_dev"));
        let db = open_memory().unwrap();
        let c = db.lock().unwrap();
        assert!(c.query_row("SELECT has('Écran 100% prêt', ?1)", [fold("100% Prêt")], |r| r.get::<_, bool>(0)).unwrap());
    }

    #[test]
    fn database_survives_a_crash_in_a_request() {
        let db = open_memory().unwrap();
        let d2 = db.clone();
        let _ = std::thread::spawn(move || {
            let c = d2.lock().unwrap();
            c.execute_batch("BEGIN; INSERT INTO spaces(name) VALUES ('à moitié')").unwrap();
            panic!("erreur interne simulée");
        }).join();
        let c = db.lock().unwrap();
        assert_eq!(c.query_row("SELECT COUNT(*) FROM spaces", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        c.unchecked_transaction().unwrap().commit().unwrap();
    }

    #[test]
    fn deleted_page_ids_are_not_reused() {
        let db = open_memory().unwrap();
        let c = db.lock().unwrap();
        let add = || { c.execute(&format!("INSERT INTO pages(id, title) VALUES ({NEXT_PAGE_ID}, 'P')"), []).unwrap(); c.last_insert_rowid() };
        let (_, b) = (add(), add());
        keep_page_ids(&c).unwrap();
        c.execute("DELETE FROM pages WHERE id=?1", [b]).unwrap();
        assert_eq!(add(), b + 1);
    }

    #[test]
    fn startup_backup_only_after_a_change() {
        let dir = std::env::temp_dir().join(format!("silverdoc-test-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("silverdoc.db").to_string_lossy().to_string();
        let db = open(&path).unwrap();
        assert!(!backed_up(&path));
        std::thread::sleep(std::time::Duration::from_millis(30));
        let f = backup(&db.reader().unwrap(), &path, "demarrage").unwrap();
        assert!(std::path::Path::new(&f).is_file() && backed_up(&path));
        std::thread::sleep(std::time::Duration::from_millis(30));
        db.lock().unwrap().execute("INSERT INTO spaces(name) VALUES ('X')", []).unwrap();
        assert!(!backed_up(&path));
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

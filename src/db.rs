//! Accès SQLite : schéma, migrations et helpers.
use rusqlite::{Connection, params};
use std::sync::{Arc, Mutex};

pub type Db = Arc<Mutex<Connection>>;

pub fn open(path: &str) -> anyhow::Result<Db> {
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    migrate(&conn)?;
    Ok(Arc::new(Mutex::new(conn)))
}

#[allow(dead_code)]
pub fn open_memory() -> anyhow::Result<Db> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    migrate(&conn)?;
    Ok(Arc::new(Mutex::new(conn)))
}

fn migrate(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch(
        r#"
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
"#,
    )?;
    Ok(())
}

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

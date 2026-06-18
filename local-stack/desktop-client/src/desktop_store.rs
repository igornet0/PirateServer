//! Single SQLite database for gRPC connection, bookmarks, and monitoring samples.

use rusqlite::Connection;
use std::path::PathBuf;

fn migrate_bookmarks(c: &Connection) -> Result<(), rusqlite::Error> {
    let mut stmt = c.prepare("PRAGMA table_info(bookmarks)")?;
    let cols: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    if !cols.iter().any(|n| n == "server_pubkey_b64") {
        c.execute(
            "ALTER TABLE bookmarks ADD COLUMN server_pubkey_b64 TEXT",
            [],
        )?;
    }
    if !cols.iter().any(|n| n == "paired") {
        c.execute(
            "ALTER TABLE bookmarks ADD COLUMN paired INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    migrate_bookmarks_host_agent(c)?;
    Ok(())
}

fn migrate_bookmarks_host_agent(c: &Connection) -> Result<(), rusqlite::Error> {
    let mut stmt = c.prepare("PRAGMA table_info(bookmarks)")?;
    let cols: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    if !cols.iter().any(|n| n == "host_agent_base_url") {
        c.execute(
            "ALTER TABLE bookmarks ADD COLUMN host_agent_base_url TEXT",
            [],
        )?;
    }
    if !cols.iter().any(|n| n == "host_agent_token") {
        c.execute("ALTER TABLE bookmarks ADD COLUMN host_agent_token TEXT", [])?;
    }
    Ok(())
}

pub fn db_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("PirateClient")
        .join("pirate_desktop.db")
}

pub fn open() -> Result<Connection, rusqlite::Error> {
    let path = db_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let c = Connection::open(path)?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS connection (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            url TEXT NOT NULL DEFAULT '',
            server_pubkey_b64 TEXT,
            paired INTEGER NOT NULL DEFAULT 0,
            project_id TEXT NOT NULL DEFAULT 'default'
        );
        CREATE TABLE IF NOT EXISTS bookmarks (
            id TEXT PRIMARY KEY,
            label TEXT NOT NULL,
            url TEXT NOT NULL UNIQUE,
            server_pubkey_b64 TEXT,
            paired INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS samples (
            ts_ms INTEGER PRIMARY KEY,
            cpu REAL NOT NULL,
            mem_used INTEGER NOT NULL
        );
        INSERT OR IGNORE INTO connection (id, url, paired, project_id) VALUES (1, '', 0, 'default');",
    )?;
    migrate_bookmarks(&c)?;
    migrate_connection_control_api(&c)?;
    migrate_control_api_jwt(&c)?;
    migrate_control_api_auth_table(&c)?;
    migrate_display_stream_prefs(&c)?;
    migrate_db_direct(&c)?;
    Ok(c)
}

fn migrate_db_direct(c: &Connection) -> Result<(), rusqlite::Error> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS db_direct_profile (
            id TEXT PRIMARY KEY NOT NULL,
            name TEXT NOT NULL,
            engine TEXT NOT NULL DEFAULT 'postgres',
            host TEXT NOT NULL DEFAULT '127.0.0.1',
            port INTEGER NOT NULL DEFAULT 5432,
            database_name TEXT,
            username TEXT,
            ssl_mode TEXT NOT NULL DEFAULT 'prefer',
            group_tag TEXT,
            order_index INTEGER NOT NULL DEFAULT 0,
            last_ok_at_ms INTEGER,
            created_at_ms INTEGER NOT NULL,
            updated_at_ms INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS db_direct_query_history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            connection_id TEXT NOT NULL,
            sql_text TEXT NOT NULL,
            ts_ms INTEGER NOT NULL,
            duration_ms INTEGER,
            ok INTEGER NOT NULL,
            err TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_db_direct_qhist_conn
            ON db_direct_query_history(connection_id, ts_ms DESC);",
    )?;
    Ok(())
}

fn migrate_control_api_jwt(c: &Connection) -> Result<(), rusqlite::Error> {
    let cols = connection_column_names(c)?;
    if !cols.iter().any(|n| n == "control_api_jwt") {
        c.execute(
            "ALTER TABLE connection ADD COLUMN control_api_jwt TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    let cols = connection_column_names(c)?;
    if !cols.iter().any(|n| n == "control_api_jwt_expires_at_ms") {
        c.execute(
            "ALTER TABLE connection ADD COLUMN control_api_jwt_expires_at_ms INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}

fn migrate_control_api_auth_table(c: &Connection) -> Result<(), rusqlite::Error> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS control_api_auth (
            base_url TEXT PRIMARY KEY,
            jwt TEXT NOT NULL DEFAULT '',
            expires_at_ms INTEGER NOT NULL DEFAULT 0
        );",
    )?;
    // One-time copy of legacy single-host JWT into per-base table.
    let row = c.query_row(
        "SELECT control_api_base_url, control_api_jwt, control_api_jwt_expires_at_ms FROM connection WHERE id = 1",
        [],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?)),
    );
    if let Ok((base, jwt, exp)) = row {
        let base = base.trim().trim_end_matches('/').to_string();
        let jwt = jwt.trim().to_string();
        if !base.is_empty() && !jwt.is_empty() {
            let _ = c.execute(
                "INSERT OR IGNORE INTO control_api_auth (base_url, jwt, expires_at_ms) VALUES (?1, ?2, ?3)",
                rusqlite::params![base, jwt, exp],
            );
        }
    }
    Ok(())
}

fn connection_column_names(c: &Connection) -> Result<Vec<String>, rusqlite::Error> {
    let mut stmt = c.prepare("PRAGMA table_info(connection)")?;
    let cols: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(cols)
}

fn migrate_display_stream_prefs(c: &Connection) -> Result<(), rusqlite::Error> {
    let mut stmt = c.prepare("PRAGMA table_info(connection)")?;
    let cols: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    if !cols.iter().any(|n| n == "display_stream_allow_receive") {
        c.execute(
            "ALTER TABLE connection ADD COLUMN display_stream_allow_receive INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !cols.iter().any(|n| n == "display_stream_allow_send") {
        c.execute(
            "ALTER TABLE connection ADD COLUMN display_stream_allow_send INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}

fn migrate_connection_control_api(c: &Connection) -> Result<(), rusqlite::Error> {
    let mut stmt = c.prepare("PRAGMA table_info(connection)")?;
    let cols: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    if !cols.iter().any(|n| n == "control_api_base_url") {
        c.execute(
            "ALTER TABLE connection ADD COLUMN control_api_base_url TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !cols.iter().any(|n| n == "control_api_base_mode") {
        c.execute(
            "ALTER TABLE connection ADD COLUMN control_api_base_mode TEXT NOT NULL DEFAULT 'auto'",
            [],
        )?;
    }
    if !cols
        .iter()
        .any(|n| n == "control_api_recent_restart_until_ms")
    {
        c.execute(
            "ALTER TABLE connection ADD COLUMN control_api_recent_restart_until_ms INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !cols.iter().any(|n| n == "control_api_direct_url") {
        c.execute(
            "ALTER TABLE connection ADD COLUMN control_api_direct_url TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    Ok(())
}

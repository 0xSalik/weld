//! SQLite storage (WAL in file mode), versioned migrations, users/projects/sessions.

use rusqlite::{params, Connection};
use std::path::Path;

pub const MIGRATION_0001: &str = include_str!("../migrations/0001_init.sql");

#[derive(Debug, Clone)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub pass_hash: String,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub description: String,
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &Path) -> Result<Db, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| e.to_string())?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| e.to_string())?;
        let db = Db { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Db, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let db = Db { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<(), String> {
        self.conn
            .execute_batch(MIGRATION_0001)
            .map_err(|e| e.to_string())
    }

    pub fn create_user(&self, name: &str, email: &str, pass_hash: &str) -> Result<User, String> {
        self.conn
            .execute(
                "INSERT INTO users(name,email,pass_hash) VALUES(?1,?2,?3)",
                params![name, email, pass_hash],
            )
            .map_err(|e| e.to_string())?;
        let id = self.conn.last_insert_rowid();
        Ok(User {
            id,
            name: name.to_string(),
            email: email.to_string(),
            pass_hash: pass_hash.to_string(),
        })
    }

    pub fn user_by_name(&self, name: &str) -> Result<Option<User>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,name,email,pass_hash FROM users WHERE name=?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![name], |r| {
                Ok(User {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    email: r.get(2)?,
                    pass_hash: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        if let Some(row) = rows.into_iter().next() {
            return row.map(Some).map_err(|e| e.to_string());
        }
        Ok(None)
    }

    pub fn create_session(&self, token: &str, user_id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO sessions(token,user_id) VALUES(?1,?2)",
                params![token, user_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn user_by_session(&self, token: &str) -> Result<Option<User>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT u.id,u.name,u.email,u.pass_hash FROM sessions s \
                 JOIN users u ON u.id=s.user_id WHERE s.token=?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![token], |r| {
                Ok(User {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    email: r.get(2)?,
                    pass_hash: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        if let Some(row) = rows.into_iter().next() {
            return row.map(Some).map_err(|e| e.to_string());
        }
        Ok(None)
    }

    pub fn delete_session(&self, token: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM sessions WHERE token=?1", params![token])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Validate a project path segment: lowercase alnum, `-`, `_`, `.`, `/` (nested later).
    pub fn valid_project_path(path: &str) -> bool {
        !path.is_empty()
            && path.len() <= 200
            && !path.starts_with('/')
            && !path.starts_with('.')
            && !path.contains("..")
            && path
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
    }

    pub fn create_project(
        &self,
        name: &str,
        parent_id: Option<i64>,
        description: &str,
    ) -> Result<Project, String> {
        let path = match parent_id {
            Some(pid) => {
                let parent_path: String = self
                    .conn
                    .query_row("SELECT path FROM projects WHERE id=?1", params![pid], |r| {
                        r.get(0)
                    })
                    .map_err(|e| e.to_string())?;
                format!("{parent_path}/{name}")
            }
            None => name.to_string(),
        };
        if !Self::valid_project_path(&path) {
            return Err("invalid project path (use letters, digits, -, _, ., /)".into());
        }
        self.conn
            .execute(
                "INSERT INTO projects(path,name,parent_id,description) VALUES(?1,?2,?3,?4)",
                params![path, name, parent_id, description],
            )
            .map_err(|e| e.to_string())?;
        Ok(Project {
            id: self.conn.last_insert_rowid(),
            path,
            name: name.to_string(),
            description: description.to_string(),
        })
    }

    pub fn project_by_path(&self, path: &str) -> Result<Option<Project>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,path,name,description FROM projects WHERE path=?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![path], |r| {
                Ok(Project {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    name: r.get(2)?,
                    description: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        if let Some(row) = rows.into_iter().next() {
            return row.map(Some).map_err(|e| e.to_string());
        }
        Ok(None)
    }

    pub fn list_projects(&self) -> Result<Vec<Project>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,path,name,description FROM projects ORDER BY path")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Project {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    name: r.get(2)?,
                    description: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn users_projects_sessions_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let u = db.create_user("alice", "a@example.com", "hash").unwrap();
        assert_eq!(db.user_by_name("alice").unwrap().unwrap().id, u.id);
        db.create_session("tok1", u.id).unwrap();
        assert_eq!(db.user_by_session("tok1").unwrap().unwrap().name, "alice");
        db.delete_session("tok1").unwrap();
        assert!(db.user_by_session("tok1").unwrap().is_none());

        let p = db.create_project("demo", None, "demo project").unwrap();
        let child = db.create_project("sub", Some(p.id), "").unwrap();
        assert_eq!(child.path, "demo/sub");
        assert_eq!(db.list_projects().unwrap().len(), 2);
        assert!(Db::valid_project_path("demo/sub-1"));
        assert!(!Db::valid_project_path("../x"));
        assert!(!Db::valid_project_path("/abs"));
    }
}

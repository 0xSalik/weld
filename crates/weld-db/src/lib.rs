//! SQLite storage (WAL in file mode), versioned migrations, users/projects/sessions.

use rusqlite::{params, Connection};
use std::path::Path;

pub const MIGRATION_0001: &str = include_str!("../migrations/0001_init.sql");
pub const MIGRATION_0002: &str = include_str!("../migrations/0002_pulls.sql");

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
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0002)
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

#[derive(Debug, Clone)]
pub struct PullRequest {
    pub id: i64,
    pub project_id: i64,
    pub number: i64,
    pub title: String,
    pub body: String,
    pub state: String,
    pub source_branch: String,
    pub target_branch: String,
    pub author_id: i64,
    pub merge_strategy: String,
}

#[derive(Debug, Clone)]
pub struct CodeComment {
    pub id: i64,
    pub project_id: i64,
    pub commit_oid: String,
    pub path: String,
    pub line_start: i64,
    pub body: String,
    pub author_id: i64,
    pub resolved: bool,
}

impl Db {
    /// Shared per-project number counter for issues and PRs (as in the original).
    pub fn allocate_number(&self, project_id: i64) -> Result<i64, String> {
        self.conn
            .execute(
                "INSERT INTO entity_counters(project_id,next_number) VALUES(?1,1) \
                 ON CONFLICT(project_id) DO UPDATE SET next_number=next_number+1",
                params![project_id],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .query_row(
                "SELECT next_number FROM entity_counters WHERE project_id=?1",
                params![project_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_pull(
        &self,
        project_id: i64,
        title: &str,
        body: &str,
        source_branch: &str,
        target_branch: &str,
        author_id: i64,
        merge_strategy: &str,
    ) -> Result<PullRequest, String> {
        let number = self.allocate_number(project_id)?;
        self.conn
            .execute(
                "INSERT INTO pull_requests(project_id,number,title,body,source_branch,target_branch,author_id,merge_strategy) \
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![project_id, number, title, body, source_branch, target_branch, author_id, merge_strategy],
            )
            .map_err(|e| e.to_string())?;
        self.pull_by_id(self.conn.last_insert_rowid())?
            .ok_or_else(|| "pull vanished".to_string())
    }

    fn pull_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PullRequest> {
        Ok(PullRequest {
            id: r.get(0)?,
            project_id: r.get(1)?,
            number: r.get(2)?,
            title: r.get(3)?,
            body: r.get(4)?,
            state: r.get(5)?,
            source_branch: r.get(6)?,
            target_branch: r.get(7)?,
            author_id: r.get(8)?,
            merge_strategy: r.get(9)?,
        })
    }
    pub fn pull_by_id(&self, id: i64) -> Result<Option<PullRequest>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM pull_requests WHERE id=?1")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![id], Self::pull_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn pull_by_number(
        &self,
        project_id: i64,
        number: i64,
    ) -> Result<Option<PullRequest>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM pull_requests WHERE project_id=?1 AND number=?2")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![project_id, number], Self::pull_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn list_pulls(&self, project_id: Option<i64>) -> Result<Vec<PullRequest>, String> {
        let sql = match project_id {
            Some(_) => "SELECT * FROM pull_requests WHERE project_id=?1 ORDER BY number DESC",
            None => "SELECT * FROM pull_requests ORDER BY id DESC LIMIT 200",
        };
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let map = |r: &rusqlite::Row<'_>| {
            Ok(PullRequest {
                id: r.get(0)?,
                project_id: r.get(1)?,
                number: r.get(2)?,
                title: r.get(3)?,
                body: r.get(4)?,
                state: r.get(5)?,
                source_branch: r.get(6)?,
                target_branch: r.get(7)?,
                author_id: r.get(8)?,
                merge_strategy: r.get(9)?,
            })
        };
        let rows: Vec<PullRequest> = if let Some(pid) = project_id {
            stmt.query_map(params![pid], map)
        } else {
            stmt.query_map([], map)
        }
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
        Ok(rows)
    }
    pub fn set_pull_state(&self, id: i64, state: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE pull_requests SET state=?1, merged_at=CASE WHEN ?1='merged' THEN datetime('now') ELSE merged_at END WHERE id=?2",
                params![state, id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn add_pr_review(
        &self,
        pr_id: i64,
        user_id: i64,
        state: &str,
        body: &str,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO pr_reviews(pr_id,user_id,state,body) VALUES(?1,?2,?3,?4)",
                params![pr_id, user_id, state, body],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn add_pr_comment(&self, pr_id: i64, user_id: i64, body: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO pr_comments(pr_id,user_id,body) VALUES(?1,?2,?3)",
                params![pr_id, user_id, body],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn pr_activity(&self, pr_id: i64) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        let mut stmt = self
            .conn
            .prepare("SELECT body FROM pr_comments WHERE pr_id=?1 ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![pr_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn add_code_comment(
        &self,
        project_id: i64,
        commit_oid: &str,
        path: &str,
        line: i64,
        body: &str,
        author_id: i64,
    ) -> Result<CodeComment, String> {
        self.conn.execute("INSERT INTO code_comments(project_id,commit_oid,path,line_start,body,author_id) VALUES(?1,?2,?3,?4,?5,?6)", params![project_id, commit_oid, path, line, body, author_id]).map_err(|e| e.to_string())?;
        Ok(CodeComment {
            id: self.conn.last_insert_rowid(),
            project_id,
            commit_oid: commit_oid.to_string(),
            path: path.to_string(),
            line_start: line,
            body: body.to_string(),
            author_id,
            resolved: false,
        })
    }
    pub fn list_code_comments(&self, project_id: i64) -> Result<Vec<CodeComment>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,commit_oid,path,line_start,body,author_id,resolved FROM code_comments WHERE project_id=?1 ORDER BY id DESC").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![project_id], |r| {
                Ok(CodeComment {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    commit_oid: r.get(2)?,
                    path: r.get(3)?,
                    line_start: r.get(4)?,
                    body: r.get(5)?,
                    author_id: r.get(6)?,
                    resolved: r.get::<_, i64>(7)? != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn resolve_code_comment(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE code_comments SET resolved=1 WHERE id=?1",
                params![id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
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

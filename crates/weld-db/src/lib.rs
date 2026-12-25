//! SQLite storage (WAL in file mode), versioned migrations, users/projects/sessions.

use rusqlite::{params, Connection};
use std::path::Path;

pub const MIGRATION_0001: &str = include_str!("../migrations/0001_init.sql");
pub const MIGRATION_0002: &str = include_str!("../migrations/0002_pulls.sql");
pub const MIGRATION_0003: &str = include_str!("../migrations/0003_issues.sql");
pub const MIGRATION_0004: &str = include_str!("../migrations/0004_builds.sql");
pub const MIGRATION_0005: &str = include_str!("../migrations/0005_packages.sql");
pub const MIGRATION_0006: &str = include_str!("../migrations/0006_workspaces.sql");
pub const MIGRATION_0007: &str = include_str!("../migrations/0007_ai.sql");
pub const MIGRATION_0008: &str = include_str!("../migrations/0008_features.sql");
pub const MIGRATION_0009: &str = include_str!("../migrations/0009_protection.sql");
pub const MIGRATION_0010: &str = include_str!("../migrations/0010_ssh.sql");
pub const MIGRATION_0011: &str = include_str!("../migrations/0011_identity.sql");
pub const MIGRATION_0012: &str = include_str!("../migrations/0012_secrets_reports.sql");
pub const MIGRATION_0013: &str = include_str!("../migrations/0013_settings.sql");

#[derive(Debug, Clone)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub pass_hash: String,
    pub totp_secret: String,
    pub totp_enabled: bool,
    pub disabled: bool,
    pub is_admin: bool,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct SiteSettings {
    pub site_name: String,
    pub allow_signups: bool,
    pub allowed_email_domain: String,
    pub default_group: String,
    pub password_min_length: i64,
    pub password_require_upper: bool,
    pub password_require_lower: bool,
    pub password_require_digit: bool,
    pub password_require_special: bool,
    pub session_timeout_minutes: i64,
    pub has_custom_logo: bool,
    pub logo_updated_at: String,
    pub smtp_host: String,
    pub smtp_port: i64,
    pub smtp_user: String,
    pub smtp_pass_enc: String,
    pub smtp_from: String,
}

impl Default for SiteSettings {
    fn default() -> Self {
        SiteSettings {
            site_name: "Weld".to_string(),
            allow_signups: true,
            allowed_email_domain: String::new(),
            default_group: String::new(),
            password_min_length: 8,
            password_require_upper: false,
            password_require_lower: false,
            password_require_digit: false,
            password_require_special: false,
            session_timeout_minutes: 0,
            has_custom_logo: false,
            logo_updated_at: String::new(),
            smtp_host: String::new(),
            smtp_port: 587,
            smtp_user: String::new(),
            smtp_pass_enc: String::new(),
            smtp_from: String::new(),
        }
    }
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
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0003)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0004)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0005)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0006)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0007)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0008)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0009)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0010)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0011)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0012)
            .map_err(|e| e.to_string())?;
        self.conn
            .execute_batch(MIGRATION_0013)
            .map_err(|e| e.to_string())?;
        self.ensure_column("users", "totp_secret", "TEXT NOT NULL DEFAULT ''")?;
        self.ensure_column("users", "totp_enabled", "INTEGER NOT NULL DEFAULT 0")?;
        self.ensure_column("users", "disabled", "INTEGER NOT NULL DEFAULT 0")?;
        self.ensure_column("users", "is_admin", "INTEGER NOT NULL DEFAULT 0")?;
        self.ensure_column("code_comments", "line_text", "TEXT NOT NULL DEFAULT ''")
    }

    fn ensure_column(&self, table: &str, column: &str, def: &str) -> Result<(), String> {
        let mut stmt = self
            .conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(|e| e.to_string())?;
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();
        if !cols.iter().any(|c| c == column) {
            self.conn
                .execute(
                    &format!("ALTER TABLE {table} ADD COLUMN {column} {def}"),
                    [],
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn create_user(&self, name: &str, email: &str, pass_hash: &str) -> Result<User, String> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
            .unwrap_or(0);
        let is_admin = count == 0;
        self.conn
            .execute(
                "INSERT INTO users(name,email,pass_hash,is_admin) VALUES(?1,?2,?3,?4)",
                params![name, email, pass_hash, is_admin as i64],
            )
            .map_err(|e| e.to_string())?;
        let id = self.conn.last_insert_rowid();
        Ok(User {
            id,
            name: name.to_string(),
            email: email.to_string(),
            pass_hash: pass_hash.to_string(),
            totp_secret: String::new(),
            totp_enabled: false,
            disabled: false,
            is_admin,
        })
    }

    pub fn user_by_name(&self, name: &str) -> Result<Option<User>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,name,email,pass_hash,totp_secret,totp_enabled,disabled,is_admin FROM users WHERE name=?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![name], |r| {
                Ok(User {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    email: r.get(2)?,
                    pass_hash: r.get(3)?,
                    totp_secret: r.get(4)?,
                    totp_enabled: r.get::<_, i64>(5)? != 0,
                    disabled: r.get::<_, i64>(6)? != 0,
                    is_admin: r.get::<_, i64>(7)? != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        if let Some(row) = rows.into_iter().next() {
            return row.map(Some).map_err(|e| e.to_string());
        }
        Ok(None)
    }

    pub fn user_by_id(&self, id: i64) -> Result<Option<User>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,name,email,pass_hash,totp_secret,totp_enabled,disabled,is_admin FROM users WHERE id=?1")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![id], |r| {
                Ok(User {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    email: r.get(2)?,
                    pass_hash: r.get(3)?,
                    totp_secret: r.get(4)?,
                    totp_enabled: r.get::<_, i64>(5)? != 0,
                    disabled: r.get::<_, i64>(6)? != 0,
                    is_admin: r.get::<_, i64>(7)? != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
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
                "SELECT u.id,u.name,u.email,u.pass_hash,u.totp_secret,u.totp_enabled,u.disabled,u.is_admin FROM sessions s \
                 JOIN users u ON u.id=s.user_id WHERE s.token=?1 \
                 AND (COALESCE((SELECT session_timeout_minutes FROM site_settings WHERE id=1),0) <= 0 \
                      OR datetime(s.created_at, '+' || CAST((SELECT session_timeout_minutes FROM site_settings WHERE id=1) AS TEXT) || ' minutes') > datetime('now'))",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![token], |r| {
                Ok(User {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    email: r.get(2)?,
                    pass_hash: r.get(3)?,
                    totp_secret: r.get(4)?,
                    totp_enabled: r.get::<_, i64>(5)? != 0,
                    disabled: r.get::<_, i64>(6)? != 0,
                    is_admin: r.get::<_, i64>(7)? != 0,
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
    pub line_text: String,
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
    #[allow(clippy::too_many_arguments)]
    pub fn add_code_comment(
        &self,
        project_id: i64,
        commit_oid: &str,
        path: &str,
        line: i64,
        body: &str,
        author_id: i64,
        line_text: &str,
    ) -> Result<CodeComment, String> {
        self.conn.execute("INSERT INTO code_comments(project_id,commit_oid,path,line_start,body,author_id,line_text) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![project_id, commit_oid, path, line, body, author_id, line_text]).map_err(|e| e.to_string())?;
        Ok(CodeComment {
            id: self.conn.last_insert_rowid(),
            project_id,
            commit_oid: commit_oid.to_string(),
            path: path.to_string(),
            line_start: line,
            body: body.to_string(),
            author_id,
            resolved: false,
            line_text: line_text.to_string(),
        })
    }
    pub fn list_code_comments(&self, project_id: i64) -> Result<Vec<CodeComment>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,commit_oid,path,line_start,body,author_id,resolved,line_text FROM code_comments WHERE project_id=?1 ORDER BY id DESC").map_err(|e| e.to_string())?;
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
                    line_text: r.get(8)?,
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

#[derive(Debug, Clone)]
pub struct Issue {
    pub id: i64,
    pub project_id: i64,
    pub number: i64,
    pub title: String,
    pub body: String,
    pub state: String,
    pub labels: String,
    pub author_id: i64,
    pub assignee_id: Option<i64>,
    pub iteration_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct Iteration {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
}

pub const ISSUE_STATES: [&str; 5] = ["Open", "Committed", "Test Ready", "Released", "Closed"];

fn issue_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Issue> {
    Ok(Issue {
        id: r.get(0)?,
        project_id: r.get(1)?,
        number: r.get(2)?,
        title: r.get(3)?,
        body: r.get(4)?,
        state: r.get(5)?,
        labels: r.get(6)?,
        author_id: r.get(7)?,
        assignee_id: r.get(8)?,
        iteration_id: r.get(9)?,
    })
}

impl Db {
    pub fn create_issue(
        &self,
        project_id: i64,
        title: &str,
        body: &str,
        labels: &str,
        author_id: i64,
    ) -> Result<Issue, String> {
        let number = self.allocate_number(project_id)?;
        self.conn.execute(
            "INSERT INTO issues(project_id,number,title,body,labels,author_id) VALUES(?1,?2,?3,?4,?5,?6)",
            params![project_id, number, title, body, labels, author_id],
        ).map_err(|e| e.to_string())?;
        self.issue_by_number(project_id, number)?
            .ok_or_else(|| "issue vanished".into())
    }
    pub fn issue_by_number(&self, project_id: i64, number: i64) -> Result<Option<Issue>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM issues WHERE project_id=?1 AND number=?2")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![project_id, number], issue_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn issue_by_id(&self, id: i64) -> Result<Option<Issue>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM issues WHERE id=?1")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![id], issue_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn list_issues(&self, project_id: Option<i64>) -> Result<Vec<Issue>, String> {
        let sql = match project_id {
            Some(_) => "SELECT * FROM issues WHERE project_id=?1 ORDER BY number DESC",
            None => "SELECT * FROM issues ORDER BY id DESC LIMIT 200",
        };
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows: Vec<Issue> = if let Some(pid) = project_id {
            stmt.query_map(params![pid], issue_from_row)
        } else {
            stmt.query_map([], issue_from_row)
        }
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
        Ok(rows)
    }
    pub fn update_issue(
        &self,
        id: i64,
        state: &str,
        labels: &str,
        assignee_id: Option<i64>,
        iteration_id: Option<i64>,
    ) -> Result<(), String> {
        self.conn.execute("UPDATE issues SET state=?1, labels=?2, assignee_id=?3, iteration_id=?4 WHERE id=?5", params![state, labels, assignee_id, iteration_id, id]).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn add_issue_comment(&self, issue_id: i64, user_id: i64, body: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO issue_comments(issue_id,user_id,body) VALUES(?1,?2,?3)",
                params![issue_id, user_id, body],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn issue_comments(&self, issue_id: i64) -> Result<Vec<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT body FROM issue_comments WHERE issue_id=?1 ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![issue_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn create_iteration(&self, project_id: i64, name: &str) -> Result<Iteration, String> {
        self.conn
            .execute(
                "INSERT INTO iterations(project_id,name) VALUES(?1,?2)",
                params![project_id, name],
            )
            .map_err(|e| e.to_string())?;
        Ok(Iteration {
            id: self.conn.last_insert_rowid(),
            project_id,
            name: name.to_string(),
        })
    }
    pub fn list_iterations(&self, project_id: i64) -> Result<Vec<Iteration>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,project_id,name FROM iterations WHERE project_id=?1 ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![project_id], |r| {
                Ok(Iteration {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    name: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn add_issue_work(
        &self,
        issue_id: i64,
        user_id: i64,
        minutes: i64,
        note: &str,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO issue_work(issue_id,user_id,minutes,note) VALUES(?1,?2,?3,?4)",
                params![issue_id, user_id, minutes, note],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn issue_work_total(&self, issue_id: i64) -> Result<i64, String> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(minutes),0) FROM issue_work WHERE issue_id=?1",
                params![issue_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())
    }
    pub fn save_query(
        &self,
        user_id: i64,
        kind: &str,
        name: &str,
        query_text: &str,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO saved_queries(user_id,kind,name,query_text) VALUES(?1,?2,?3,?4)",
                params![user_id, kind, name, query_text],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn saved_queries(&self, user_id: i64, kind: &str) -> Result<Vec<(String, String)>, String> {
        let mut stmt = self.conn.prepare("SELECT name,query_text FROM saved_queries WHERE user_id=?1 AND kind=?2 ORDER BY id").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id, kind], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    /// Find-or-create a system user (service desk inbound mail author).
    pub fn system_user(&self, name: &str) -> Result<User, String> {
        if let Some(u) = self.user_by_name(name)? {
            return Ok(u);
        }
        self.create_user(
            name,
            &format!("{name}@weld.invalid"),
            "!", /* locked: cannot log in */
        )
    }
}

#[derive(Debug, Clone)]
pub struct Build {
    pub id: i64,
    pub project_id: i64,
    pub number: i64,
    pub job_name: String,
    pub branch: String,
    pub commit_oid: String,
    pub status: String,
    pub executor: String,
    pub parameters: String,
}

#[derive(Debug, Clone)]
pub struct Agent {
    pub id: i64,
    pub name: String,
    pub token: String,
    pub attributes: String,
}

fn build_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Build> {
    Ok(Build {
        id: r.get(0)?,
        project_id: r.get(1)?,
        number: r.get(2)?,
        job_name: r.get(3)?,
        branch: r.get(4)?,
        commit_oid: r.get(5)?,
        status: r.get(6)?,
        executor: r.get(7)?,
        parameters: r.get(8)?,
    })
}

impl Db {
    pub fn create_build(
        &self,
        project_id: i64,
        job_name: &str,
        branch: &str,
        commit_oid: &str,
        executor: &str,
        parameters: &str,
    ) -> Result<Build, String> {
        // Build numbers are per-project sequential via a dedicated counter row
        // keyed by negative project id to avoid colliding with issue/PR numbers.
        let number = self.allocate_number(-project_id)?;
        self.conn.execute(
            "INSERT INTO builds(project_id,number,job_name,branch,commit_oid,executor,parameters) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![project_id, number, job_name, branch, commit_oid, executor, parameters],
        ).map_err(|e| e.to_string())?;
        self.build_by_id(self.conn.last_insert_rowid())?
            .ok_or_else(|| "build vanished".into())
    }
    pub fn build_by_id(&self, id: i64) -> Result<Option<Build>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,number,job_name,branch,commit_oid,status,executor,parameters FROM builds WHERE id=?1").map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![id], build_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn list_builds(
        &self,
        project_id: Option<i64>,
        job_name: Option<&str>,
    ) -> Result<Vec<Build>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,number,job_name,branch,commit_oid,status,executor,parameters FROM builds ORDER BY id DESC LIMIT 200").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], build_from_row)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            let b = r.map_err(|e| e.to_string())?;
            if project_id.map(|p| p == b.project_id).unwrap_or(true)
                && job_name.map(|j| j == b.job_name).unwrap_or(true)
            {
                out.push(b);
            }
        }
        Ok(out)
    }
    pub fn set_build_status(&self, id: i64, status: &str) -> Result<(), String> {
        self.conn.execute("UPDATE builds SET status=?1, finished_at=CASE WHEN ?1 IN ('success','failed','cancelled') THEN datetime('now') ELSE finished_at END WHERE id=?2", params![status, id]).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn next_queued_agent_build(&self) -> Result<Option<Build>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,number,job_name,branch,commit_oid,status,executor,parameters FROM builds WHERE status='queued' AND executor='agent' ORDER BY id LIMIT 1").map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map([], build_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn create_agent(&self, name: &str, token: &str, attributes: &str) -> Result<Agent, String> {
        self.conn
            .execute(
                "INSERT INTO agents(name,token,attributes) VALUES(?1,?2,?3)",
                params![name, token, attributes],
            )
            .map_err(|e| e.to_string())?;
        Ok(Agent {
            id: self.conn.last_insert_rowid(),
            name: name.to_string(),
            token: token.to_string(),
            attributes: attributes.to_string(),
        })
    }
    pub fn agent_by_token(&self, token: &str) -> Result<Option<Agent>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,name,token,attributes FROM agents WHERE token=?1")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![token], |r| {
                Ok(Agent {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    token: r.get(2)?,
                    attributes: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn touch_agent(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE agents SET last_seen_at=datetime('now') WHERE id=?1",
                params![id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn list_agents(&self) -> Result<Vec<Agent>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,name,token,attributes FROM agents ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Agent {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    token: r.get(2)?,
                    attributes: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
}

#[derive(Debug, Clone)]
pub struct Pack {
    pub id: i64,
    pub project_id: i64,
    pub format: String,
    pub name: String,
    pub version: String,
    pub filename: String,
    pub blob_sha256: String,
    pub size: i64,
}

fn pack_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Pack> {
    Ok(Pack {
        id: r.get(0)?,
        project_id: r.get(1)?,
        format: r.get(2)?,
        name: r.get(3)?,
        version: r.get(4)?,
        filename: r.get(5)?,
        blob_sha256: r.get(6)?,
        size: r.get(7)?,
    })
}

impl Db {
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_pack(
        &self,
        project_id: i64,
        format: &str,
        name: &str,
        version: &str,
        filename: &str,
        sha256: &str,
        size: i64,
    ) -> Result<Pack, String> {
        self.conn
            .execute(
                "INSERT INTO packs(project_id,format,name,version,filename,blob_sha256,size) VALUES(?1,?2,?3,?4,?5,?6,?7) \
                 ON CONFLICT(project_id,format,name,version,filename) DO UPDATE SET blob_sha256=?6, size=?7",
                params![project_id, format, name, version, filename, sha256, size],
            )
            .map_err(|e| e.to_string())?;
        self.pack_by_key(project_id, format, name, version, filename)?
            .ok_or_else(|| "pack vanished".into())
    }
    pub fn pack_by_key(
        &self,
        project_id: i64,
        format: &str,
        name: &str,
        version: &str,
        filename: &str,
    ) -> Result<Option<Pack>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,format,name,version,filename,blob_sha256,size FROM packs WHERE project_id=?1 AND format=?2 AND name=?3 AND version=?4 AND filename=?5").map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(
                params![project_id, format, name, version, filename],
                pack_from_row,
            )
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn pack_by_filename(
        &self,
        project_id: i64,
        filename: &str,
    ) -> Result<Option<Pack>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,format,name,version,filename,blob_sha256,size FROM packs WHERE project_id=?1 AND filename=?2 ORDER BY id DESC LIMIT 1").map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![project_id, filename], pack_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn pack_by_blob(&self, project_id: i64, sha256: &str) -> Result<Option<Pack>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,format,name,version,filename,blob_sha256,size FROM packs WHERE project_id=?1 AND blob_sha256=?2 ORDER BY id DESC LIMIT 1").map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![project_id, sha256], pack_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn list_packs(
        &self,
        project_id: Option<i64>,
        format: Option<&str>,
        name: Option<&str>,
    ) -> Result<Vec<Pack>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,format,name,version,filename,blob_sha256,size FROM packs ORDER BY id DESC LIMIT 500").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], pack_from_row)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            let p = r.map_err(|e| e.to_string())?;
            if project_id.map(|pid| pid == p.project_id).unwrap_or(true)
                && format.map(|f| f == p.format).unwrap_or(true)
                && name.map(|n| n == p.name).unwrap_or(true)
            {
                out.push(p);
            }
        }
        Ok(out)
    }
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub id: i64,
    pub project_id: i64,
    pub user_id: i64,
    pub name: String,
    pub branch: String,
    pub image: String,
    pub command: String,
    pub status: String,
}

fn workspace_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Workspace> {
    Ok(Workspace {
        id: r.get(0)?,
        project_id: r.get(1)?,
        user_id: r.get(2)?,
        name: r.get(3)?,
        branch: r.get(4)?,
        image: r.get(5)?,
        command: r.get(6)?,
        status: r.get(7)?,
    })
}

impl Db {
    pub fn create_workspace(
        &self,
        project_id: i64,
        user_id: i64,
        name: &str,
        branch: &str,
        image: &str,
        command: &str,
    ) -> Result<Workspace, String> {
        self.conn.execute(
            "INSERT INTO workspaces(project_id,user_id,name,branch,image,command) VALUES(?1,?2,?3,?4,?5,?6)",
            params![project_id, user_id, name, branch, image, command],
        ).map_err(|e| e.to_string())?;
        self.workspace_by_id(self.conn.last_insert_rowid())?
            .ok_or_else(|| "workspace vanished".into())
    }
    pub fn workspace_by_id(&self, id: i64) -> Result<Option<Workspace>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,user_id,name,branch,image,command,status FROM workspaces WHERE id=?1").map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![id], workspace_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn list_workspaces(&self, project_id: Option<i64>) -> Result<Vec<Workspace>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,user_id,name,branch,image,command,status FROM workspaces ORDER BY id DESC LIMIT 200").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], workspace_from_row)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            let w = r.map_err(|e| e.to_string())?;
            if project_id.map(|p| p == w.project_id).unwrap_or(true) {
                out.push(w);
            }
        }
        Ok(out)
    }
    pub fn set_workspace_status(&self, id: i64, status: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE workspaces SET status=?1 WHERE id=?2",
                params![status, id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn delete_workspace(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM workspaces WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct AiSettings {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl Db {
    pub fn ai_settings(&self) -> Result<AiSettings, String> {
        self.conn
            .query_row(
                "SELECT base_url,api_key,model FROM ai_settings WHERE id=1",
                [],
                |r| {
                    Ok(AiSettings {
                        base_url: r.get(0)?,
                        api_key: r.get(1)?,
                        model: r.get(2)?,
                    })
                },
            )
            .map_err(|e| e.to_string())
    }
    pub fn set_ai_settings(&self, s: &AiSettings) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO ai_settings(id,base_url,api_key,model) VALUES(1,?1,?2,?3) ON CONFLICT(id) DO UPDATE SET base_url=?1,api_key=?2,model=?3",
                params![s.base_url, s.api_key, s.model],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct AuditEntry {
    pub id: i64,
    pub user_id: Option<i64>,
    pub action: String,
    pub target: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct Dashboard {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub gadgets: String,
}

impl Db {
    pub fn now_unix(&self) -> i64 {
        self.conn
            .query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |r| {
                r.get(0)
            })
            .unwrap_or(0)
    }
    pub fn cluster_heartbeat(&self, name: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO cluster_nodes(name) VALUES(?1) ON CONFLICT(name) DO UPDATE SET last_seen_at=datetime('now')",
                params![name],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn cluster_nodes(&self) -> Result<Vec<(String, String)>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT name,last_seen_at FROM cluster_nodes ORDER BY created_at")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn create_dashboard(
        &self,
        user_id: i64,
        name: &str,
        gadgets: &str,
    ) -> Result<Dashboard, String> {
        self.conn
            .execute(
                "INSERT INTO dashboards(user_id,name,gadgets) VALUES(?1,?2,?3)",
                params![user_id, name, gadgets],
            )
            .map_err(|e| e.to_string())?;
        Ok(Dashboard {
            id: self.conn.last_insert_rowid(),
            user_id,
            name: name.to_string(),
            gadgets: gadgets.to_string(),
        })
    }
    pub fn list_dashboards(&self, user_id: i64) -> Result<Vec<Dashboard>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,user_id,name,gadgets FROM dashboards WHERE user_id=?1 ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |r| {
                Ok(Dashboard {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    name: r.get(2)?,
                    gadgets: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn set_project_quota(&self, project_id: i64, quota_bytes: i64) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO project_quotas(project_id,quota_bytes) VALUES(?1,?2) ON CONFLICT(project_id) DO UPDATE SET quota_bytes=?2",
                params![project_id, quota_bytes],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn project_quota(&self, project_id: i64) -> Result<i64, String> {
        let v: Option<i64> = self
            .conn
            .query_row(
                "SELECT quota_bytes FROM project_quotas WHERE project_id=?1",
                params![project_id],
                |r| r.get(0),
            )
            .ok();
        Ok(v.unwrap_or(0))
    }
    pub fn audit(&self, user_id: Option<i64>, action: &str, target: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO audit_log(user_id,action,target) VALUES(?1,?2,?3)",
                params![user_id, action, target],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn audit_log(&self) -> Result<Vec<AuditEntry>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,user_id,action,target,created_at FROM audit_log ORDER BY id DESC LIMIT 200")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(AuditEntry {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    action: r.get(2)?,
                    target: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
}

#[derive(Debug, Clone)]
pub struct ProtectionRule {
    pub id: i64,
    pub project_id: i64,
    pub pattern: String,
    pub forbid_force_push: bool,
    pub required_approvals: i64,
}

impl Db {
    pub fn set_protection(
        &self,
        project_id: i64,
        pattern: &str,
        forbid_force_push: bool,
        required_approvals: i64,
    ) -> Result<ProtectionRule, String> {
        self.conn.execute(
            "INSERT INTO branch_protection(project_id,pattern,forbid_force_push,required_approvals) VALUES(?1,?2,?3,?4) \
             ON CONFLICT(project_id,pattern) DO UPDATE SET forbid_force_push=?3, required_approvals=?4",
            params![project_id, pattern, forbid_force_push as i64, required_approvals.max(0)],
        ).map_err(|e| e.to_string())?;
        let id: i64 = self
            .conn
            .query_row(
                "SELECT id FROM branch_protection WHERE project_id=?1 AND pattern=?2",
                params![project_id, pattern],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(ProtectionRule {
            id,
            project_id,
            pattern: pattern.to_string(),
            forbid_force_push,
            required_approvals: required_approvals.max(0),
        })
    }
    pub fn list_protection(&self, project_id: i64) -> Result<Vec<ProtectionRule>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,pattern,forbid_force_push,required_approvals FROM branch_protection WHERE project_id=?1 ORDER BY pattern").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![project_id], |r| {
                Ok(ProtectionRule {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    pattern: r.get(2)?,
                    forbid_force_push: r.get::<_, i64>(3)? != 0,
                    required_approvals: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn delete_protection(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM branch_protection WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    /// Distinct users whose latest review on this PR is an approval.
    pub fn pr_approval_count(&self, pr_id: i64) -> Result<i64, String> {
        self.conn.query_row(
            "SELECT COUNT(DISTINCT user_id) FROM pr_reviews WHERE pr_id=?1 AND state='approved'",
            params![pr_id],
            |r| r.get(0),
        ).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct SshKey {
    pub id: i64,
    pub user_id: i64,
    pub label: String,
    pub public_key: String,
    pub fingerprint: String,
}

impl Db {
    pub fn add_ssh_key(
        &self,
        user_id: i64,
        label: &str,
        public_key: &str,
        fingerprint: &str,
    ) -> Result<SshKey, String> {
        self.conn
            .execute(
                "INSERT INTO ssh_keys(user_id,label,public_key,fingerprint) VALUES(?1,?2,?3,?4)",
                params![user_id, label, public_key, fingerprint],
            )
            .map_err(|e| e.to_string())?;
        Ok(SshKey {
            id: self.conn.last_insert_rowid(),
            user_id,
            label: label.to_string(),
            public_key: public_key.to_string(),
            fingerprint: fingerprint.to_string(),
        })
    }
    pub fn list_ssh_keys(&self, user_id: i64) -> Result<Vec<SshKey>, String> {
        let mut stmt = self.conn.prepare("SELECT id,user_id,label,public_key,fingerprint FROM ssh_keys WHERE user_id=?1 ORDER BY id").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |r| {
                Ok(SshKey {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    label: r.get(2)?,
                    public_key: r.get(3)?,
                    fingerprint: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn delete_ssh_key(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM ssh_keys WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    /// Match an OpenSSH public key line (algorithm + base64 blob, ignoring comment).
    pub fn user_by_ssh_key(&self, openssh: &str) -> Result<Option<User>, String> {
        let mut parts = openssh.split_whitespace();
        let (Some(algo), Some(blob)) = (parts.next(), parts.next()) else {
            return Ok(None);
        };
        let normalized = format!("{algo} {blob}");
        let mut stmt = self.conn.prepare("SELECT u.id,u.name,u.email,u.pass_hash,u.totp_secret,u.totp_enabled,u.disabled,u.is_admin FROM ssh_keys k JOIN users u ON u.id=k.user_id WHERE k.public_key LIKE ?1").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![format!("{normalized}%")], |r| {
                Ok(User {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    email: r.get(2)?,
                    pass_hash: r.get(3)?,
                    totp_secret: r.get(4)?,
                    totp_enabled: r.get::<_, i64>(5)? != 0,
                    disabled: r.get::<_, i64>(6)? != 0,
                    is_admin: r.get::<_, i64>(7)? != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        if let Some(row) = rows.into_iter().next() {
            let u = row.map_err(|e| e.to_string())?;
            return Ok(Some(u));
        }
        Ok(None)
    }
}

#[derive(Debug, Clone)]
pub struct AccessToken {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct Notification {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub link: String,
    pub is_read: bool,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct Webhook {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
    pub url: String,
    pub events: String,
    pub secret: String,
}

#[derive(Debug, Clone)]
pub struct GpgKey {
    pub id: i64,
    pub user_id: i64,
    pub label: String,
    pub public_key: String,
    pub fingerprint: String,
}

impl Db {
    fn user_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<User> {
        Ok(User {
            id: r.get(0)?,
            name: r.get(1)?,
            email: r.get(2)?,
            pass_hash: r.get(3)?,
            totp_secret: r.get(4)?,
            totp_enabled: r.get::<_, i64>(5)? != 0,
            disabled: r.get::<_, i64>(6)? != 0,
            is_admin: r.get::<_, i64>(7)? != 0,
        })
    }
    pub fn user_by_email(&self, email: &str) -> Result<Option<User>, String> {
        let mut stmt = self.conn.prepare("SELECT id,name,email,pass_hash,totp_secret,totp_enabled,disabled,is_admin FROM users WHERE email=?1").map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![email], Self::user_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => r.map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    }
    pub fn list_users(&self) -> Result<Vec<User>, String> {
        let mut stmt = self.conn.prepare("SELECT id,name,email,pass_hash,totp_secret,totp_enabled,disabled,is_admin FROM users ORDER BY id").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(User {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    email: r.get(2)?,
                    pass_hash: r.get(3)?,
                    totp_secret: r.get(4)?,
                    totp_enabled: r.get::<_, i64>(5)? != 0,
                    disabled: r.get::<_, i64>(6)? != 0,
                    is_admin: r.get::<_, i64>(7)? != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn set_user_admin(&self, id: i64, admin: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE users SET is_admin=?1 WHERE id=?2",
                params![admin as i64, id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn set_user_disabled(&self, id: i64, disabled: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE users SET disabled=?1 WHERE id=?2",
                params![disabled as i64, id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn set_user_password_hash(&self, id: i64, hash: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE users SET pass_hash=?1 WHERE id=?2",
                params![hash, id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn set_totp(&self, user_id: i64, secret: &str, enabled: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE users SET totp_secret=?1, totp_enabled=?2 WHERE id=?3",
                params![secret, enabled as i64, user_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // Access tokens (hash only stored)
    pub fn create_access_token(
        &self,
        user_id: i64,
        name: &str,
        token_hash: &str,
    ) -> Result<AccessToken, String> {
        self.conn
            .execute(
                "INSERT INTO access_tokens(user_id,name,token_hash) VALUES(?1,?2,?3)",
                params![user_id, name, token_hash],
            )
            .map_err(|e| e.to_string())?;
        Ok(AccessToken {
            id: self.conn.last_insert_rowid(),
            user_id,
            name: name.to_string(),
            created_at: String::new(),
        })
    }
    pub fn list_access_tokens(&self, user_id: i64) -> Result<Vec<AccessToken>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,user_id,name,created_at FROM access_tokens WHERE user_id=?1 ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |r| {
                Ok(AccessToken {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    name: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn delete_access_token(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM access_tokens WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn user_by_access_token(&self, token_hash: &str) -> Result<Option<User>, String> {
        let mut stmt = self.conn.prepare("SELECT u.id,u.name,u.email,u.pass_hash,u.totp_secret,u.totp_enabled,u.disabled,u.is_admin FROM access_tokens t JOIN users u ON u.id=t.user_id WHERE t.token_hash=?1").map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![token_hash], Self::user_from_row)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => {
                let u = r.map_err(|e| e.to_string())?;
                let _ = self.conn.execute(
                    "UPDATE access_tokens SET last_used_at=datetime('now') WHERE token_hash=?1",
                    params![token_hash],
                );
                Ok(Some(u))
            }
            None => Ok(None),
        }
    }

    // Pending tokens (password reset / 2fa challenge)
    pub fn create_pending_token(
        &self,
        user_id: i64,
        kind: &str,
        token_hash: &str,
        expires_unix: i64,
    ) -> Result<(), String> {
        self.conn.execute("INSERT INTO pending_tokens(user_id,kind,token_hash,expires_unix) VALUES(?1,?2,?3,?4)", params![user_id, kind, token_hash, expires_unix]).map_err(|e| e.to_string())?;
        Ok(())
    }
    /// Look up a pending token's user without consuming it.
    pub fn pending_user(
        &self,
        kind: &str,
        token_hash: &str,
        now_unix: i64,
    ) -> Result<Option<i64>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT user_id,expires_unix FROM pending_tokens WHERE kind=?1 AND token_hash=?2 AND used=0")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![kind, token_hash], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(r) => {
                let (uid, expires) = r.map_err(|e| e.to_string())?;
                if expires > 0 && now_unix > expires {
                    return Ok(None);
                }
                Ok(Some(uid))
            }
            None => Ok(None),
        }
    }
    pub fn consume_pending_token(
        &self,
        kind: &str,
        token_hash: &str,
        now_unix: i64,
    ) -> Result<Option<i64>, String> {
        let mut stmt = self.conn.prepare("SELECT id,user_id,expires_unix FROM pending_tokens WHERE kind=?1 AND token_hash=?2 AND used=0").map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![kind, token_hash], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let found = match rows.next() {
            Some(r) => Some(r.map_err(|e| e.to_string())?),
            None => None,
        };
        let Some((id, user_id, expires)) = found else {
            return Ok(None);
        };
        if expires > 0 && now_unix > expires {
            return Ok(None);
        }
        self.conn
            .execute("UPDATE pending_tokens SET used=1 WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(Some(user_id))
    }

    // Notifications
    pub fn notify(&self, user_id: i64, kind: &str, title: &str, link: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO notifications(user_id,kind,title,link) VALUES(?1,?2,?3,?4)",
                params![user_id, kind, title, link],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn list_notifications(
        &self,
        user_id: i64,
        unread_only: bool,
    ) -> Result<Vec<Notification>, String> {
        let sql = if unread_only {
            "SELECT id,kind,title,link,is_read,created_at FROM notifications WHERE user_id=?1 AND is_read=0 ORDER BY id DESC LIMIT 100"
        } else {
            "SELECT id,kind,title,link,is_read,created_at FROM notifications WHERE user_id=?1 ORDER BY id DESC LIMIT 100"
        };
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |r| {
                Ok(Notification {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    title: r.get(2)?,
                    link: r.get(3)?,
                    is_read: r.get::<_, i64>(4)? != 0,
                    created_at: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn mark_notifications_read(&self, user_id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE notifications SET is_read=1 WHERE user_id=?1",
                params![user_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn unread_notification_count(&self, user_id: i64) -> Result<i64, String> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM notifications WHERE user_id=?1 AND is_read=0",
                params![user_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())
    }

    // Reactions (toggle same emoji off)
    pub fn toggle_reaction(
        &self,
        kind: &str,
        entity_id: i64,
        user_id: i64,
        emoji: &str,
    ) -> Result<(), String> {
        let exists: i64 = self.conn.query_row("SELECT COUNT(*) FROM reactions WHERE entity_kind=?1 AND entity_id=?2 AND user_id=?3 AND emoji=?4", params![kind, entity_id, user_id, emoji], |r| r.get(0)).unwrap_or(0);
        if exists > 0 {
            self.conn.execute("DELETE FROM reactions WHERE entity_kind=?1 AND entity_id=?2 AND user_id=?3 AND emoji=?4", params![kind, entity_id, user_id, emoji]).map_err(|e| e.to_string())?;
        } else {
            self.conn.execute("INSERT INTO reactions(entity_kind,entity_id,user_id,emoji) VALUES(?1,?2,?3,?4)", params![kind, entity_id, user_id, emoji]).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn reaction_counts(
        &self,
        kind: &str,
        entity_id: i64,
    ) -> Result<Vec<(String, i64)>, String> {
        let mut stmt = self.conn.prepare("SELECT emoji,COUNT(*) FROM reactions WHERE entity_kind=?1 AND entity_id=?2 GROUP BY emoji ORDER BY emoji").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![kind, entity_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    // Watches
    pub fn toggle_watch(&self, kind: &str, entity_id: i64, user_id: i64) -> Result<bool, String> {
        let exists: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM watches WHERE entity_kind=?1 AND entity_id=?2 AND user_id=?3",
                params![kind, entity_id, user_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists > 0 {
            self.conn
                .execute(
                    "DELETE FROM watches WHERE entity_kind=?1 AND entity_id=?2 AND user_id=?3",
                    params![kind, entity_id, user_id],
                )
                .map_err(|e| e.to_string())?;
            Ok(false)
        } else {
            self.conn
                .execute(
                    "INSERT INTO watches(entity_kind,entity_id,user_id) VALUES(?1,?2,?3)",
                    params![kind, entity_id, user_id],
                )
                .map_err(|e| e.to_string())?;
            Ok(true)
        }
    }
    pub fn is_watching(&self, kind: &str, entity_id: i64, user_id: i64) -> Result<bool, String> {
        let c: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM watches WHERE entity_kind=?1 AND entity_id=?2 AND user_id=?3",
                params![kind, entity_id, user_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        Ok(c > 0)
    }
    pub fn watchers(&self, kind: &str, entity_id: i64) -> Result<Vec<i64>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT user_id FROM watches WHERE entity_kind=?1 AND entity_id=?2")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![kind, entity_id], |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    // Webhooks
    pub fn create_webhook(
        &self,
        project_id: i64,
        name: &str,
        url: &str,
        events: &str,
        secret: &str,
    ) -> Result<Webhook, String> {
        self.conn
            .execute(
                "INSERT INTO webhooks(project_id,name,url,events,secret) VALUES(?1,?2,?3,?4,?5)",
                params![project_id, name, url, events, secret],
            )
            .map_err(|e| e.to_string())?;
        Ok(Webhook {
            id: self.conn.last_insert_rowid(),
            project_id,
            name: name.to_string(),
            url: url.to_string(),
            events: events.to_string(),
            secret: secret.to_string(),
        })
    }
    pub fn list_webhooks(&self, project_id: i64) -> Result<Vec<Webhook>, String> {
        let mut stmt = self.conn.prepare("SELECT id,project_id,name,url,events,secret FROM webhooks WHERE project_id=?1 ORDER BY id").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![project_id], |r| {
                Ok(Webhook {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    name: r.get(2)?,
                    url: r.get(3)?,
                    events: r.get(4)?,
                    secret: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn delete_webhook(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM webhooks WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // GPG keys
    pub fn add_gpg_key(
        &self,
        user_id: i64,
        label: &str,
        public_key: &str,
        fingerprint: &str,
    ) -> Result<GpgKey, String> {
        self.conn
            .execute(
                "INSERT INTO gpg_keys(user_id,label,public_key,fingerprint) VALUES(?1,?2,?3,?4)",
                params![user_id, label, public_key, fingerprint],
            )
            .map_err(|e| e.to_string())?;
        Ok(GpgKey {
            id: self.conn.last_insert_rowid(),
            user_id,
            label: label.to_string(),
            public_key: public_key.to_string(),
            fingerprint: fingerprint.to_string(),
        })
    }
    pub fn list_gpg_keys(&self, user_id: i64) -> Result<Vec<GpgKey>, String> {
        let mut stmt = self.conn.prepare("SELECT id,user_id,label,public_key,fingerprint FROM gpg_keys WHERE user_id=?1 ORDER BY id").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |r| {
                Ok(GpgKey {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    label: r.get(2)?,
                    public_key: r.get(3)?,
                    fingerprint: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn delete_gpg_key(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM gpg_keys WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // Groups
    pub fn create_group(&self, name: &str) -> Result<i64, String> {
        self.conn
            .execute("INSERT INTO groups(name) VALUES(?1)", params![name])
            .map_err(|e| e.to_string())?;
        Ok(self.conn.last_insert_rowid())
    }
    pub fn list_groups(&self) -> Result<Vec<(i64, String)>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,name FROM groups ORDER BY name")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn add_group_member(&self, group_id: i64, user_id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR IGNORE INTO group_members(group_id,user_id) VALUES(?1,?2)",
                params![group_id, user_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn group_members(&self, group_id: i64) -> Result<Vec<String>, String> {
        let mut stmt = self.conn.prepare("SELECT u.name FROM group_members m JOIN users u ON u.id=m.user_id WHERE m.group_id=?1 ORDER BY u.name").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![group_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    // Last-commit-per-path cache
    pub fn last_commit_cache_get(
        &self,
        project_id: i64,
        head_oid: &str,
    ) -> Result<Vec<(String, String, String, String)>, String> {
        let mut stmt = self.conn.prepare("SELECT path,author,message,committed_at FROM last_commit_cache WHERE project_id=?1 AND head_oid=?2").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![project_id, head_oid], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn last_commit_cache_put(
        &self,
        project_id: i64,
        head_oid: &str,
        rows_data: &[(String, String, String, String)],
    ) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM last_commit_cache WHERE project_id=?1 AND head_oid!=?2",
                params![project_id, head_oid],
            )
            .ok();
        for (path, author, message, at) in rows_data {
            self.conn.execute(
                "INSERT OR REPLACE INTO last_commit_cache(project_id,head_oid,path,author,message,committed_at) VALUES(?1,?2,?3,?4,?5,?6)",
                params![project_id, head_oid, path, author, message, at],
            ).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

impl Db {
    pub fn mark_notification_read(&self, user_id: i64, id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE notifications SET is_read=1 WHERE user_id=?1 AND id=?2",
                params![user_id, id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct BuildReport {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub summary: String,
    pub filename: String,
}

impl Db {
    pub fn set_secret(&self, project_id: i64, name: &str, value_enc: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO project_secrets(project_id,name,value_enc) VALUES(?1,?2,?3) ON CONFLICT(project_id,name) DO UPDATE SET value_enc=?3",
                params![project_id, name, value_enc],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn secret_names(&self, project_id: i64) -> Result<Vec<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT name FROM project_secrets WHERE project_id=?1 ORDER BY name")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![project_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn secret_value(&self, project_id: i64, name: &str) -> Result<Option<String>, String> {
        let v: Option<String> = self
            .conn
            .query_row(
                "SELECT value_enc FROM project_secrets WHERE project_id=?1 AND name=?2",
                params![project_id, name],
                |r| r.get(0),
            )
            .ok();
        Ok(v)
    }
    pub fn all_secrets(&self, project_id: i64) -> Result<Vec<(String, String)>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT name,value_enc FROM project_secrets WHERE project_id=?1 ORDER BY name")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![project_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
    pub fn delete_secret(&self, project_id: i64, name: &str) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM project_secrets WHERE project_id=?1 AND name=?2",
                params![project_id, name],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn add_build_report(
        &self,
        build_id: i64,
        kind: &str,
        name: &str,
        summary: &str,
        filename: &str,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO build_reports(build_id,kind,name,summary,filename) VALUES(?1,?2,?3,?4,?5)",
                params![build_id, kind, name, summary, filename],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn list_build_reports(&self, build_id: i64) -> Result<Vec<BuildReport>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,kind,name,summary,filename FROM build_reports WHERE build_id=?1 ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![build_id], |r| {
                Ok(BuildReport {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    summary: r.get(3)?,
                    filename: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
}

impl Db {
    /// Insert an issue with an explicit number (backup import), bumping the shared counter.
    #[allow(clippy::too_many_arguments)]
    pub fn import_issue(
        &self,
        project_id: i64,
        number: i64,
        title: &str,
        body: &str,
        state: &str,
        labels: &str,
        author_id: i64,
    ) -> Result<Issue, String> {
        self.conn.execute(
            "INSERT INTO issues(project_id,number,title,body,state,labels,author_id) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![project_id, number, title, body, state, labels, author_id],
        ).map_err(|e| e.to_string())?;
        self.bump_counter(project_id, number)?;
        self.issue_by_number(project_id, number)?
            .ok_or_else(|| "issue vanished".into())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn import_pull(
        &self,
        project_id: i64,
        number: i64,
        title: &str,
        body: &str,
        state: &str,
        source_branch: &str,
        target_branch: &str,
        author_id: i64,
        merge_strategy: &str,
    ) -> Result<PullRequest, String> {
        self.conn.execute(
            "INSERT INTO pull_requests(project_id,number,title,body,state,source_branch,target_branch,author_id,merge_strategy) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![project_id, number, title, body, state, source_branch, target_branch, author_id, merge_strategy],
        ).map_err(|e| e.to_string())?;
        self.bump_counter(project_id, number)?;
        self.pull_by_number(project_id, number)?
            .ok_or_else(|| "pull vanished".into())
    }
    pub fn user_count(&self) -> i64 {
        self.conn
            .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn site_settings(&self) -> Result<SiteSettings, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT site_name,allow_signups,allowed_email_domain,default_group,\
             password_min_length,password_require_upper,password_require_lower,\
             password_require_digit,password_require_special,session_timeout_minutes,\
             (logo_data IS NOT NULL),logo_updated_at,smtp_host,smtp_port,smtp_user,\
             smtp_pass_enc,smtp_from FROM site_settings WHERE id=1",
            )
            .map_err(|e| e.to_string())?;
        let row = stmt.query_row([], |r| {
            Ok(SiteSettings {
                site_name: r.get(0)?,
                allow_signups: r.get::<_, i64>(1)? != 0,
                allowed_email_domain: r.get(2)?,
                default_group: r.get(3)?,
                password_min_length: r.get(4)?,
                password_require_upper: r.get::<_, i64>(5)? != 0,
                password_require_lower: r.get::<_, i64>(6)? != 0,
                password_require_digit: r.get::<_, i64>(7)? != 0,
                password_require_special: r.get::<_, i64>(8)? != 0,
                session_timeout_minutes: r.get(9)?,
                has_custom_logo: r.get::<_, i64>(10)? != 0,
                logo_updated_at: r.get(11)?,
                smtp_host: r.get(12)?,
                smtp_port: r.get(13)?,
                smtp_user: r.get(14)?,
                smtp_pass_enc: r.get(15)?,
                smtp_from: r.get(16)?,
            })
        });
        match row {
            Ok(s) => Ok(s),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(SiteSettings::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn set_site_settings(&self, s: &SiteSettings) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO site_settings(id,site_name,allow_signups,allowed_email_domain,default_group,\
                 password_min_length,password_require_upper,password_require_lower,password_require_digit,\
                 password_require_special,session_timeout_minutes,smtp_host,smtp_port,smtp_user,smtp_pass_enc,smtp_from) \
                 VALUES(1,?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15) \
                 ON CONFLICT(id) DO UPDATE SET site_name=?1,allow_signups=?2,allowed_email_domain=?3,\
                 default_group=?4,password_min_length=?5,password_require_upper=?6,password_require_lower=?7,\
                 password_require_digit=?8,password_require_special=?9,session_timeout_minutes=?10,\
                 smtp_host=?11,smtp_port=?12,smtp_user=?13,smtp_pass_enc=?14,smtp_from=?15",
                params![
                    s.site_name,
                    s.allow_signups as i64,
                    s.allowed_email_domain,
                    s.default_group,
                    s.password_min_length,
                    s.password_require_upper as i64,
                    s.password_require_lower as i64,
                    s.password_require_digit as i64,
                    s.password_require_special as i64,
                    s.session_timeout_minutes,
                    s.smtp_host,
                    s.smtp_port,
                    s.smtp_user,
                    s.smtp_pass_enc,
                    s.smtp_from,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_logo(&self, data: &[u8], mime: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE site_settings SET logo_data=?1,logo_mime=?2,logo_updated_at=datetime('now') WHERE id=1",
                params![data, mime],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn clear_logo(&self) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE site_settings SET logo_data=NULL,logo_mime='',logo_updated_at='' WHERE id=1",
                [],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn custom_logo(&self) -> Result<Option<(Vec<u8>, String)>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT logo_data,logo_mime FROM site_settings WHERE id=1 AND logo_data IS NOT NULL")
            .map_err(|e| e.to_string())?;
        let row = stmt.query_row([], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?))
        });
        match row {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn add_user_to_group_by_name(&self, group_name: &str, user_id: i64) -> bool {
        let name = group_name.trim();
        if name.is_empty() {
            return false;
        }
        let groups = match self.list_groups() {
            Ok(g) => g,
            Err(_) => return false,
        };
        let gid = groups
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
            .map(|(id, _)| *id);
        match gid {
            Some(id) => self.add_group_member(id, user_id).is_ok(),
            None => false,
        }
    }

    pub fn backup_to(&self, path: &Path) -> Result<(), String> {
        let _ = std::fs::remove_file(path);
        self.conn
            .execute(
                "VACUUM INTO ?1",
                params![path.to_string_lossy().to_string()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn bump_counter(&self, project_id: i64, at_least: i64) -> Result<(), String> {
        self.conn.execute(
            "INSERT INTO entity_counters(project_id,next_number) VALUES(?1,?2) ON CONFLICT(project_id) DO UPDATE SET next_number=MAX(next_number,?2)",
            params![project_id, at_least],
        ).map_err(|e| e.to_string())?;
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

    #[test]
    fn site_settings_roundtrip_and_logo() {
        let db = Db::open_in_memory().unwrap();
        let d = db.site_settings().unwrap();
        assert_eq!(d.site_name, "Weld");
        assert!(d.allow_signups);
        assert_eq!(d.password_min_length, 8);
        assert!(!d.has_custom_logo);
        assert_eq!(db.user_count(), 0);

        let mut s = d.clone();
        s.site_name = "Acme Git".to_string();
        s.allow_signups = false;
        s.allowed_email_domain = "*.example.com".to_string();
        s.default_group = "devs".to_string();
        s.password_min_length = 12;
        s.password_require_upper = true;
        s.session_timeout_minutes = 60;
        s.smtp_host = "smtp.example.com".to_string();
        s.smtp_port = 465;
        db.set_site_settings(&s).unwrap();
        let got = db.site_settings().unwrap();
        assert_eq!(got.site_name, "Acme Git");
        assert!(!got.allow_signups);
        assert_eq!(got.allowed_email_domain, "*.example.com");
        assert_eq!(got.default_group, "devs");
        assert_eq!(got.password_min_length, 12);
        assert!(got.password_require_upper);
        assert_eq!(got.session_timeout_minutes, 60);
        assert_eq!(got.smtp_host, "smtp.example.com");
        assert_eq!(got.smtp_port, 465);

        db.set_logo(b"<svg/>", "image/svg+xml").unwrap();
        assert!(db.site_settings().unwrap().has_custom_logo);
        let (bytes, mime) = db.custom_logo().unwrap().unwrap();
        assert_eq!(bytes, b"<svg/>");
        assert_eq!(mime, "image/svg+xml");
        db.clear_logo().unwrap();
        assert!(!db.site_settings().unwrap().has_custom_logo);
        assert!(db.custom_logo().unwrap().is_none());

        let u = db.create_user("bob", "b@example.com", "hash").unwrap();
        db.create_group("devs").unwrap();
        assert!(db.add_user_to_group_by_name("Devs", u.id));
        assert_eq!(db.user_count(), 1);
    }
}

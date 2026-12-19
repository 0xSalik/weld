-- Branch protection rules (pattern is a glob like "main" or "release/*")
CREATE TABLE IF NOT EXISTS branch_protection (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    pattern TEXT NOT NULL,
    forbid_force_push INTEGER NOT NULL DEFAULT 1,
    required_approvals INTEGER NOT NULL DEFAULT 0,
    UNIQUE(project_id, pattern)
);

-- P7: packages (content-addressed blobs under site/projects/<id>/packages/)
CREATE TABLE IF NOT EXISTS packs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    format TEXT NOT NULL DEFAULT 'generic',
    name TEXT NOT NULL,
    version TEXT NOT NULL DEFAULT '',
    filename TEXT NOT NULL,
    blob_sha256 TEXT NOT NULL,
    size INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(project_id, format, name, version, filename)
);

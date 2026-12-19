-- P9: AI settings (singleton row id=1)
CREATE TABLE IF NOT EXISTS ai_settings (
    id INTEGER PRIMARY KEY,
    base_url TEXT NOT NULL DEFAULT '',
    api_key TEXT NOT NULL DEFAULT '',
    model TEXT NOT NULL DEFAULT ''
);
INSERT OR IGNORE INTO ai_settings(id) VALUES (1);

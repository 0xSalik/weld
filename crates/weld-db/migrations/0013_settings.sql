CREATE TABLE IF NOT EXISTS site_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    site_name TEXT NOT NULL DEFAULT 'Weld',
    allow_signups INTEGER NOT NULL DEFAULT 1,
    allowed_email_domain TEXT NOT NULL DEFAULT '',
    default_group TEXT NOT NULL DEFAULT '',
    password_min_length INTEGER NOT NULL DEFAULT 8,
    password_require_upper INTEGER NOT NULL DEFAULT 0,
    password_require_lower INTEGER NOT NULL DEFAULT 0,
    password_require_digit INTEGER NOT NULL DEFAULT 0,
    password_require_special INTEGER NOT NULL DEFAULT 0,
    session_timeout_minutes INTEGER NOT NULL DEFAULT 0,
    logo_data BLOB,
    logo_mime TEXT NOT NULL DEFAULT '',
    logo_updated_at TEXT NOT NULL DEFAULT '',
    smtp_host TEXT NOT NULL DEFAULT '',
    smtp_port INTEGER NOT NULL DEFAULT 587,
    smtp_user TEXT NOT NULL DEFAULT '',
    smtp_pass_enc TEXT NOT NULL DEFAULT '',
    smtp_from TEXT NOT NULL DEFAULT ''
);
INSERT OR IGNORE INTO site_settings(id) VALUES (1);

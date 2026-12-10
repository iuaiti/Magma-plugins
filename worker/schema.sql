CREATE TABLE IF NOT EXISTS pings (
  at INTEGER NOT NULL,
  session TEXT NOT NULL,
  build TEXT NOT NULL,
  os TEXT NOT NULL,
  arch TEXT NOT NULL,
  cores INTEGER NOT NULL,
  memory_mb INTEGER NOT NULL,
  players INTEGER NOT NULL,
  entities INTEGER NOT NULL,
  tick_ms REAL NOT NULL,
  uptime_s INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS pings_at ON pings (at);
CREATE TABLE IF NOT EXISTS crashes (
  at INTEGER NOT NULL,
  build TEXT NOT NULL,
  description TEXT NOT NULL,
  thread TEXT NOT NULL,
  location TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS crashes_at ON crashes (at);
CREATE TABLE IF NOT EXISTS payments (
  message_id TEXT PRIMARY KEY,
  at INTEGER NOT NULL,
  kind TEXT NOT NULL,
  from_name TEXT NOT NULL,
  amount_cents INTEGER NOT NULL,
  currency TEXT NOT NULL,
  monthly INTEGER NOT NULL,
  tier TEXT,
  public INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS payments_at ON payments (at);
CREATE TABLE IF NOT EXISTS sponsors (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  url TEXT NOT NULL,
  description TEXT NOT NULL,
  kofi_name TEXT NOT NULL,
  shown INTEGER NOT NULL,
  featured INTEGER NOT NULL,
  name_in_logo INTEGER NOT NULL,
  logo BLOB,
  logo_type TEXT,
  updated INTEGER NOT NULL,
  created INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS milestones (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  percent REAL NOT NULL,
  icon BLOB,
  icon_type TEXT,
  preset TEXT,
  description TEXT,
  updated INTEGER NOT NULL,
  created INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

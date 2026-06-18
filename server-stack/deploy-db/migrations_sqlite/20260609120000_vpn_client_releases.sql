-- VPN client OTA releases (PirateVPN UI artifacts).

CREATE TABLE IF NOT EXISTS vpn_client_releases (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  version TEXT NOT NULL,
  platform TEXT NOT NULL,
  arch TEXT NOT NULL,
  artifact_kind TEXT NOT NULL,
  storage_path TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  size_bytes INTEGER NOT NULL,
  notes TEXT,
  published INTEGER NOT NULL DEFAULT 0,
  published_at TEXT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  UNIQUE (version, platform, arch)
);

CREATE INDEX IF NOT EXISTS vpn_client_releases_platform_arch_published_idx
  ON vpn_client_releases (platform, arch, published, version);

CREATE TABLE IF NOT EXISTS vpn_client_release_policy (
  id INTEGER NOT NULL CHECK (id = 1) PRIMARY KEY,
  min_version TEXT NOT NULL DEFAULT '0.0.0',
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

INSERT OR IGNORE INTO vpn_client_release_policy (id, min_version) VALUES (1, '0.0.0');

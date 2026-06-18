-- VPN client OTA releases (PirateVPN UI artifacts).

CREATE TABLE vpn_client_releases (
  id BIGSERIAL PRIMARY KEY,
  version TEXT NOT NULL,
  platform TEXT NOT NULL,
  arch TEXT NOT NULL,
  artifact_kind TEXT NOT NULL,
  storage_path TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  size_bytes BIGINT NOT NULL,
  notes TEXT,
  published BOOLEAN NOT NULL DEFAULT FALSE,
  published_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE (version, platform, arch)
);

CREATE INDEX vpn_client_releases_platform_arch_published_idx
  ON vpn_client_releases (platform, arch, published, version);

CREATE TABLE vpn_client_release_policy (
  id INTEGER NOT NULL CHECK (id = 1) PRIMARY KEY,
  min_version TEXT NOT NULL DEFAULT '0.0.0',
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO vpn_client_release_policy (id, min_version) VALUES (1, '0.0.0');

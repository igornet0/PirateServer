//! VPN client OTA release metadata.

use chrono::{DateTime, Utc};
use semver::Version;
use sqlx::FromRow;

use crate::DbError;
use crate::DbStore;

#[derive(Debug, Clone, serde::Serialize, FromRow)]
pub struct VpnClientReleaseRow {
    pub id: i64,
    pub version: String,
    pub platform: String,
    pub arch: String,
    pub artifact_kind: String,
    pub storage_path: String,
    pub sha256: String,
    pub size_bytes: i64,
    pub notes: Option<String>,
    pub published: bool,
    pub published_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
struct VpnClientReleaseRowSqlite {
    id: i64,
    version: String,
    platform: String,
    arch: String,
    artifact_kind: String,
    storage_path: String,
    sha256: String,
    size_bytes: i64,
    notes: Option<String>,
    published: i64,
    published_at: Option<String>,
    created_at: String,
}

impl From<VpnClientReleaseRowSqlite> for VpnClientReleaseRow {
    fn from(r: VpnClientReleaseRowSqlite) -> Self {
        let parse_dt = |s: &str| {
            DateTime::parse_from_rfc3339(s)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now())
        };
        let opt = |o: Option<String>| o.map(|t| parse_dt(&t));
        Self {
            id: r.id,
            version: r.version,
            platform: r.platform,
            arch: r.arch,
            artifact_kind: r.artifact_kind,
            storage_path: r.storage_path,
            sha256: r.sha256,
            size_bytes: r.size_bytes,
            notes: r.notes,
            published: r.published != 0,
            published_at: opt(r.published_at),
            created_at: parse_dt(&r.created_at),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct VpnClientReleasePolicyRow {
    pub min_version: String,
    pub updated_at: DateTime<Utc>,
}

pub fn version_satisfies_min(client: &str, min: &str) -> bool {
    match (Version::parse(client), Version::parse(min)) {
        (Ok(c), Ok(m)) => c >= m,
        _ => true,
    }
}

pub fn update_required(client: &str, min: &str) -> bool {
    !version_satisfies_min(client, min)
}

impl DbStore {
    pub async fn vpn_client_list_releases(&self) -> Result<Vec<VpnClientReleaseRow>, DbError> {
        let q = r#"
            SELECT id, version, platform, arch, artifact_kind, storage_path,
                   sha256, size_bytes, notes, published, published_at, created_at
            FROM vpn_client_releases
            ORDER BY created_at DESC, id DESC
        "#;
        match self {
            Self::Postgres(pool) => {
                Ok(sqlx::query_as::<_, VpnClientReleaseRow>(q).fetch_all(pool).await?)
            }
            Self::Sqlite(pool) => Ok(sqlx::query_as::<_, VpnClientReleaseRowSqlite>(q)
                .fetch_all(pool)
                .await?
                .into_iter()
                .map(Into::into)
                .collect()),
        }
    }

    pub async fn vpn_client_get_release(&self, id: i64) -> Result<Option<VpnClientReleaseRow>, DbError> {
        let q = r#"
            SELECT id, version, platform, arch, artifact_kind, storage_path,
                   sha256, size_bytes, notes, published, published_at, created_at
            FROM vpn_client_releases WHERE id = $1
        "#;
        match self {
            Self::Postgres(pool) => {
                Ok(sqlx::query_as::<_, VpnClientReleaseRow>(q)
                    .bind(id)
                    .fetch_optional(pool)
                    .await?)
            }
            Self::Sqlite(pool) => Ok(sqlx::query_as::<_, VpnClientReleaseRowSqlite>(q)
                .bind(id)
                .fetch_optional(pool)
                .await?
                .map(Into::into)),
        }
    }

    pub async fn vpn_client_insert_release(
        &self,
        version: &str,
        platform: &str,
        arch: &str,
        artifact_kind: &str,
        storage_path: &str,
        sha256: &str,
        size_bytes: i64,
        notes: Option<&str>,
    ) -> Result<VpnClientReleaseRow, DbError> {
        match self {
            Self::Postgres(pool) => {
                let row = sqlx::query_as::<_, VpnClientReleaseRow>(
                    r#"
                    INSERT INTO vpn_client_releases
                      (version, platform, arch, artifact_kind, storage_path, sha256, size_bytes, notes)
                    VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                    ON CONFLICT (version, platform, arch) DO UPDATE SET
                      artifact_kind = EXCLUDED.artifact_kind,
                      storage_path = EXCLUDED.storage_path,
                      sha256 = EXCLUDED.sha256,
                      size_bytes = EXCLUDED.size_bytes,
                      notes = EXCLUDED.notes,
                      published = FALSE,
                      published_at = NULL
                    RETURNING id, version, platform, arch, artifact_kind, storage_path,
                              sha256, size_bytes, notes, published, published_at, created_at
                    "#,
                )
                .bind(version)
                .bind(platform)
                .bind(arch)
                .bind(artifact_kind)
                .bind(storage_path)
                .bind(sha256)
                .bind(size_bytes)
                .bind(notes)
                .fetch_one(pool)
                .await?;
                Ok(row)
            }
            Self::Sqlite(pool) => {
                sqlx::query(
                    r#"
                    INSERT INTO vpn_client_releases
                      (version, platform, arch, artifact_kind, storage_path, sha256, size_bytes, notes)
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT (version, platform, arch) DO UPDATE SET
                      artifact_kind = excluded.artifact_kind,
                      storage_path = excluded.storage_path,
                      sha256 = excluded.sha256,
                      size_bytes = excluded.size_bytes,
                      notes = excluded.notes,
                      published = 0,
                      published_at = NULL
                    "#,
                )
                .bind(version)
                .bind(platform)
                .bind(arch)
                .bind(artifact_kind)
                .bind(storage_path)
                .bind(sha256)
                .bind(size_bytes)
                .bind(notes)
                .execute(pool)
                .await?;
                let row = sqlx::query_as::<_, VpnClientReleaseRowSqlite>(
                    r#"
                    SELECT id, version, platform, arch, artifact_kind, storage_path,
                           sha256, size_bytes, notes, published, published_at, created_at
                    FROM vpn_client_releases
                    WHERE version = ? AND platform = ? AND arch = ?
                    "#,
                )
                .bind(version)
                .bind(platform)
                .bind(arch)
                .fetch_one(pool)
                .await?;
                Ok(row.into())
            }
        }
    }

    pub async fn vpn_client_set_published(
        &self,
        id: i64,
        published: bool,
    ) -> Result<Option<VpnClientReleaseRow>, DbError> {
        match self {
            Self::Postgres(pool) => {
                let row = sqlx::query_as::<_, VpnClientReleaseRow>(
                    r#"
                    UPDATE vpn_client_releases
                    SET published = $2,
                        published_at = CASE WHEN $2 THEN NOW() ELSE NULL END
                    WHERE id = $1
                    RETURNING id, version, platform, arch, artifact_kind, storage_path,
                              sha256, size_bytes, notes, published, published_at, created_at
                    "#,
                )
                .bind(id)
                .bind(published)
                .fetch_optional(pool)
                .await?;
                Ok(row)
            }
            Self::Sqlite(pool) => {
                let now = Utc::now().to_rfc3339();
                sqlx::query(
                    r#"
                    UPDATE vpn_client_releases
                    SET published = ?,
                        published_at = CASE WHEN ? = 1 THEN ? ELSE NULL END
                    WHERE id = ?
                    "#,
                )
                .bind(if published { 1i64 } else { 0 })
                .bind(if published { 1i64 } else { 0 })
                .bind(&now)
                .bind(id)
                .execute(pool)
                .await?;
                self.vpn_client_get_release(id).await
            }
        }
    }

    pub async fn vpn_client_delete_release(&self, id: i64) -> Result<bool, DbError> {
        match self {
            Self::Postgres(pool) => {
                let r = sqlx::query("DELETE FROM vpn_client_releases WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?;
                Ok(r.rows_affected() > 0)
            }
            Self::Sqlite(pool) => {
                let r = sqlx::query("DELETE FROM vpn_client_releases WHERE id = ?")
                    .bind(id)
                    .execute(pool)
                    .await?;
                Ok(r.rows_affected() > 0)
            }
        }
    }

    pub async fn vpn_client_get_policy(&self) -> Result<VpnClientReleasePolicyRow, DbError> {
        match self {
            Self::Postgres(pool) => {
                let row: (String, DateTime<Utc>) = sqlx::query_as(
                    "SELECT min_version, updated_at FROM vpn_client_release_policy WHERE id = 1",
                )
                .fetch_one(pool)
                .await?;
                Ok(VpnClientReleasePolicyRow {
                    min_version: row.0,
                    updated_at: row.1,
                })
            }
            Self::Sqlite(pool) => {
                let row: (String, String) = sqlx::query_as(
                    "SELECT min_version, updated_at FROM vpn_client_release_policy WHERE id = 1",
                )
                .fetch_one(pool)
                .await?;
                let updated_at = DateTime::parse_from_rfc3339(&row.1)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());
                Ok(VpnClientReleasePolicyRow {
                    min_version: row.0,
                    updated_at,
                })
            }
        }
    }

    pub async fn vpn_client_set_min_version(&self, min_version: &str) -> Result<VpnClientReleasePolicyRow, DbError> {
        match self {
            Self::Postgres(pool) => {
                sqlx::query(
                    r#"
                    UPDATE vpn_client_release_policy
                    SET min_version = $1, updated_at = NOW()
                    WHERE id = 1
                    "#,
                )
                .bind(min_version)
                .execute(pool)
                .await?;
                self.vpn_client_get_policy().await
            }
            Self::Sqlite(pool) => {
                let now = Utc::now().to_rfc3339();
                sqlx::query(
                    r#"
                    UPDATE vpn_client_release_policy
                    SET min_version = ?, updated_at = ?
                    WHERE id = 1
                    "#,
                )
                .bind(min_version)
                .bind(&now)
                .execute(pool)
                .await?;
                self.vpn_client_get_policy().await
            }
        }
    }

    /// Best published release for platform/arch with version >= min_version (highest semver).
    pub async fn vpn_client_best_published_release(
        &self,
        platform: &str,
        arch: &str,
        min_version: &str,
    ) -> Result<Option<VpnClientReleaseRow>, DbError> {
        let rows = self.vpn_client_list_releases().await?;
        let min_v = Version::parse(min_version).ok();
        let mut best: Option<VpnClientReleaseRow> = None;
        for row in rows {
            if !row.published {
                continue;
            }
            if row.platform != platform || row.arch != arch {
                continue;
            }
            let Ok(v) = Version::parse(&row.version) else {
                continue;
            };
            if let Some(ref m) = min_v {
                if v < *m {
                    continue;
                }
            }
            if let Some(ref b) = best {
                if let Ok(bv) = Version::parse(&b.version) {
                    if v <= bv {
                        continue;
                    }
                }
            }
            best = Some(row);
        }
        Ok(best)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_satisfies_min_works() {
        assert!(version_satisfies_min("0.2.0", "0.2.0"));
        assert!(version_satisfies_min("0.2.1", "0.2.0"));
        assert!(!version_satisfies_min("0.1.9", "0.2.0"));
        assert!(update_required("0.1.0", "0.2.0"));
        assert!(!update_required("0.2.0", "0.2.0"));
    }

    #[tokio::test]
    async fn vpn_client_releases_sqlite_roundtrip() {
        let db = DbStore::connect("sqlite::memory:").await.expect("connect");
        db.migrate().await.expect("migrate");
        let row = db
            .vpn_client_insert_release(
                "0.2.0",
                "macos",
                "arm64",
                "tgz",
                "releases/vpn-client/0.2.0/macos-arm64/app.tar.gz",
                "abc123",
                1024,
                Some("test"),
            )
            .await
            .expect("insert");
        assert_eq!(row.version, "0.2.0");
        assert!(!row.published);
        db.vpn_client_set_published(row.id, true)
            .await
            .expect("publish");
        db.vpn_client_set_min_version("0.2.0").await.expect("policy");
        let policy = db.vpn_client_get_policy().await.expect("get policy");
        assert_eq!(policy.min_version, "0.2.0");
        let best = db
            .vpn_client_best_published_release("macos", "arm64", "0.2.0")
            .await
            .expect("best");
        assert!(best.is_some());
    }
}

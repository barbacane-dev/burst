//! The keys Burst signs its own access tokens with (ADR-015).

use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct SigningKeyRow {
    pub id: Uuid,
    pub algorithm: String,
    /// PKCS #8 DER.
    pub private_key: Vec<u8>,
}

/// The keys not retired, newest first: the first one signs.
pub async fn list_active(pool: &PgPool) -> Result<Vec<SigningKeyRow>, sqlx::Error> {
    sqlx::query_as::<_, SigningKeyRow>(
        "SELECT id, algorithm, private_key FROM signing_keys \
         WHERE retired_at IS NULL ORDER BY created_at DESC, id DESC",
    )
    .fetch_all(pool)
    .await
}

/// The keys not retired, after inserting the one `generate` makes when there
/// are none. An advisory lock makes nodes starting together agree on one key.
pub async fn ensure_one(
    pool: &PgPool,
    generate: impl FnOnce() -> Result<SigningKeyRow, String>,
) -> Result<Vec<SigningKeyRow>, String> {
    // Any constant shared by every node: "burst signing keys".
    const LOCK: i64 = 0x6275_7273_745f_736b;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let any: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM signing_keys WHERE retired_at IS NULL LIMIT 1")
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    if any.is_none() {
        let key = generate()?;
        sqlx::query("INSERT INTO signing_keys (id, algorithm, private_key) VALUES ($1, $2, $3)")
            .bind(key.id)
            .bind(&key.algorithm)
            .bind(&key.private_key)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    list_active(pool).await.map_err(|e| e.to_string())
}

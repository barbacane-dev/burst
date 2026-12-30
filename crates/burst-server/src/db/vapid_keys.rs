//! The key Burst signs its pushes with (ADR-019).

use sqlx::PgPool;
use uuid::Uuid;

/// The instance's VAPID key, PKCS #8 DER, after inserting the one `generate`
/// makes when there is none. An advisory lock makes nodes starting together
/// agree on one key.
pub async fn ensure_one(
    pool: &PgPool,
    generate: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    // Any constant shared by every node: "burst vapid key".
    const LOCK: i64 = 0x6275_7273_745f_766b;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let existing: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT private_key FROM vapid_keys ORDER BY created_at, id LIMIT 1")
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    let key = match existing {
        Some((key,)) => key,
        None => {
            let key = generate()?;
            sqlx::query("INSERT INTO vapid_keys (id, private_key) VALUES ($1, $2)")
                .bind(Uuid::now_v7())
                .bind(&key)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            key
        }
    };
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(key)
}

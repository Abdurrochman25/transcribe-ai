//! Query tabel `users` — docs/04-database-design.md.

use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::user::UserRow;

const COLUMNS: &str = "id, email, password_hash, name, avatar_url, role::text AS role, plan::text AS plan, created_at, google_sub";

pub async fn insert(
    db: &PgPool,
    id: Uuid,
    email: &str,
    password_hash: &str,
    name: &str,
) -> Result<UserRow, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(&format!(
        "INSERT INTO users (id, email, password_hash, name)
         VALUES ($1, $2, $3, $4)
         RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(email)
    .bind(password_hash)
    .bind(name)
    .fetch_one(db)
    .await
}

pub async fn find_by_email(db: &PgPool, email: &str) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(&format!(
        "SELECT {COLUMNS} FROM users
         WHERE email = $1 AND deleted_at IS NULL"
    ))
    .bind(email)
    .fetch_optional(db)
    .await
}

pub async fn find_by_id(db: &PgPool, id: Uuid) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(&format!(
        "SELECT {COLUMNS} FROM users
         WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(db)
    .await
}

// ===== SSO Google (docs/03 §Auth Google) =====

/// Buat akun SSO-only (tanpa password) — email sudah diverifikasi Google.
pub async fn insert_google(
    db: &PgPool,
    id: Uuid,
    email: &str,
    name: &str,
    google_sub: &str,
) -> Result<UserRow, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(&format!(
        "INSERT INTO users (id, email, password_hash, name, google_sub)
         VALUES ($1, $2, NULL, $3, $4)
         RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(email)
    .bind(name)
    .bind(google_sub)
    .fetch_one(db)
    .await
}

/// Hubungkan akun email+password yang sudah ada dengan Google sub.
pub async fn link_google(db: &PgPool, id: Uuid, google_sub: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET google_sub = $2 WHERE id = $1")
        .bind(id)
        .bind(google_sub)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn find_by_google_sub(
    db: &PgPool,
    google_sub: &str,
) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(&format!(
        "SELECT {COLUMNS} FROM users
         WHERE google_sub = $1 AND deleted_at IS NULL"
    ))
    .bind(google_sub)
    .fetch_optional(db)
    .await
}

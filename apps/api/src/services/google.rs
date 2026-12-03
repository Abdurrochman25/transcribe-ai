//! SSO Google (OAuth 2.0 authorization code) — docs/03 §Auth Google.
//!
//! Alur: `/auth/google/url` (state ber-JWT → redirect Google) →
//! `/auth/google/callback` (tukar code → userinfo → find-or-create user →
//! cookie refresh + redirect ke web). State JWT = CSRF binding (10 menit);
//! MVP tanpa PKCE (client rahasia sisi server) — catat di docs.
//!
//! Endpoint Google dibuat konfigurabel (`google_*_base`) agar bisa
//! di-mock wiremock di test integrasi. Validasi id_token via JWKS
//! menyusul; MVP memakai userinfo endpoint via TLS (docs/08).

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use crate::config::Config;
use crate::error::AppError;
use crate::repositories;

use super::auth::{AuthOutcome, issue_session};

const STATE_TTL_SECS: i64 = 600;

/// State anti-CSRF — JWT terpendek yang mengikat sesi authorize ke callback.
#[derive(Debug, Serialize, Deserialize)]
pub struct GoogleState {
    pub nonce: String,
    /// Path web tujuan setelah login (default "/dashboard").
    pub next: String,
    /// Kode undangan beta (diperlukan saat membuat akun baru di beta tertutup).
    #[serde(default)]
    pub invite: Option<String>,
    pub exp: i64,
}

pub fn google_enabled(cfg: &Config) -> bool {
    cfg.google_client_id.is_some() && cfg.google_client_secret.is_some()
}

fn state_claims(cfg: &Config, next: &str, invite: Option<&str>) -> (GoogleState, String) {
    let state = GoogleState {
        nonce: Uuid::now_v7().to_string(),
        next: sanitize_next(next),
        invite: invite.map(str::to_string),
        exp: (OffsetDateTime::now_utc() + TimeDuration::seconds(STATE_TTL_SECS)).unix_timestamp(),
    };
    let jwt = jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &state,
        &jsonwebtoken::EncodingKey::from_secret(cfg.jwt_secret.as_bytes()),
    )
    .expect("encode state jwt");
    (state, jwt)
}

fn verify_state(cfg: &Config, raw: &str) -> Result<GoogleState, AppError> {
    let data = jsonwebtoken::decode::<GoogleState>(
        raw,
        &jsonwebtoken::DecodingKey::from_secret(cfg.jwt_secret.as_bytes()),
        &jsonwebtoken::Validation::default(),
    )
    .map_err(|_| AppError::Unauthenticated("state login Google tidak valid atau kedaluwarsa"))?;
    Ok(data.claims)
}

/// Hanya path relatif aman (anti open-redirect).
fn sanitize_next(next: &str) -> String {
    let n = next.trim();
    if n.starts_with('/') && !n.starts_with("//") && n.len() <= 200 {
        n.to_string()
    } else {
        "/dashboard".to_string()
    }
}

/// URL authorize Google + state (dipanggil tombol "Masuk dengan Google").
pub fn authorize_url(
    cfg: &Config,
    next: &str,
    invite: Option<&str>,
) -> Result<(String, GoogleState), AppError> {
    let Some(client_id) = cfg.google_client_id.as_deref() else {
        return Err(AppError::Conflict(
            "login Google tidak diaktifkan di server ini",
        ));
    };
    let (state, jwt) = state_claims(cfg, next, invite);
    let url = format!(
        "{}/o/oauth2/v2/auth?response_type=code&client_id={}&redirect_uri={}&scope=openid%20email%20profile&state={}&prompt=select_account",
        cfg.google_auth_base,
        urlencode(client_id),
        urlencode(&cfg.google_redirect_uri),
        urlencode(&jwt),
    );
    Ok((url, state))
}

fn urlencode(s: &str) -> String {
    // Cukup untuk komponen URL yang kita kendalikan (tanpa dependency baru).
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct GoogleProfile {
    sub: String,
    email: String,
    email_verified: Option<bool>,
    name: Option<String>,
}

/// Tukar code → userinfo → user (find-or-create) → sesi.
pub async fn login_with_code(
    db: &PgPool,
    cfg: &Config,
    code: &str,
    state: &str,
    user_agent: Option<&str>,
    ip: Option<&str>,
) -> Result<(AuthOutcome, String /* next */), AppError> {
    let state = verify_state(cfg, state)?;

    let Some(client_id) = cfg.google_client_id.as_deref() else {
        return Err(AppError::Conflict(
            "login Google tidak diaktifkan di server ini",
        ));
    };
    let Some(client_secret) = cfg.google_client_secret.as_deref() else {
        return Err(AppError::Conflict(
            "login Google tidak diaktifkan di server ini",
        ));
    };

    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| AppError::Internal(anyhow::anyhow!("http client: {e}")))?;

    // 1) Tukar authorization code → access token.
    let token: TokenResponse = http
        .post(format!("{}/token", cfg.google_token_base))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("redirect_uri", cfg.google_redirect_uri.as_str()),
        ])
        .send()
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("token Google: {e}")))?
        .error_for_status()
        .map_err(|_| AppError::Unauthenticated("kode login Google tidak valid"))?
        .json()
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("parse token Google: {e}")))?;

    // 2) Ambil profil via userinfo (email_verified WAJIB true — docs/08 §1).
    let profile: GoogleProfile = http
        .get(&cfg.google_userinfo_url)
        .bearer_auth(&token.access_token)
        .send()
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("userinfo Google: {e}")))?
        .error_for_status()
        .map_err(|_| AppError::Unauthenticated("profil Google tidak bisa diambil"))?
        .json()
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("parse profil Google: {e}")))?;

    if profile.email_verified != Some(true) {
        return Err(AppError::Unauthenticated(
            "email Google belum terverifikasi — verifikasi dulu di akun Google Anda",
        ));
    }

    // 3) Find-or-create: sub → email (link) → buat baru.
    let user = match repositories::users::find_by_google_sub(db, &profile.sub).await? {
        Some(user) => user,
        None => match repositories::users::find_by_email(db, profile.email.trim()).await? {
            Some(existing) => {
                repositories::users::link_google(db, existing.id, &profile.sub).await?;
                tracing::info!(user_id = %existing.id, "akun email terhubung ke Google");
                existing
            }
            None => {
                // Akun BARU via SSO tetap tergantung kode undangan saat beta tertutup
                // (login akun lama tidak — docs/08).
                super::auth::validate_invite_code(cfg, state.invite.as_deref())?;
                let name = profile.name.as_deref().unwrap_or("Pengguna Google");
                let user = repositories::users::insert_google(
                    db,
                    Uuid::now_v7(),
                    profile.email.trim(),
                    name,
                    &profile.sub,
                )
                .await?;
                tracing::info!(user_id = %user.id, "akun Google baru dibuat");
                user
            }
        },
    };

    let outcome = issue_session(db, cfg, &user, user_agent, ip).await?;
    Ok((outcome, state.next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_jwt_verifikasi_dan_next_disanitasi() {
        let mut cfg = crate::config::Config::default_for_test();
        cfg.google_client_id = Some("cid".into());
        cfg.google_client_secret = Some("sec".into());

        let (url, state) = authorize_url(&cfg, "/t/abc", None).unwrap();
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth"));
        assert!(url.contains("client_id=cid"));
        assert_eq!(state.next, "/t/abc");

        let jwt = url
            .split("state=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap();
        let decoded = verify_state(&cfg, jwt).unwrap();
        assert_eq!(decoded.next, "/t/abc");

        // Open-redirect ditolak.
        let (_, s) = authorize_url(&cfg, "https://jahat.example", None).unwrap();
        assert_eq!(s.next, "/dashboard");
        let (_, s) = authorize_url(&cfg, "//evil", None).unwrap();
        assert_eq!(s.next, "/dashboard");
    }
}

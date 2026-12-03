//! Konfigurasi aplikasi — seluruhnya dari environment, fail-fast saat start.
//! Lihat docs/05-backend-design.md §3.

use std::env;

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Text,
    Json,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    /// TODO(fase-3): menjadi wajib saat worker transkripsi aktif.
    pub groq_api_key: Option<String>,
    pub groq_base_url: String,
    pub cors_allowed_origins: Vec<String>,
    pub log_format: LogFormat,
    pub access_token_ttl_secs: i64,
    pub refresh_token_ttl_secs: i64,
    /// Set true di produksi (HTTPS) agar cookie refresh hanya dikirim via https.
    pub cookie_secure: bool,
    /// Kode undangan beta; None = pendaftaran terbuka (docs/10 fase 5).
    pub beta_invite_code: Option<String>,
    // ===== SSO Google (docs/03 §Auth Google) =====
    /// Client ID OAuth Google; None = SSO dinonaktifkan.
    pub google_client_id: Option<String>,
    pub google_client_secret: Option<String>,
    /// Callback terdaftar di Google, mis. `https://api.dom.ain/api/v1/auth/google/callback`.
    pub google_redirect_uri: String,
    /// URL web untuk redirect setelah login (default: origin CORS pertama).
    pub google_web_origin: String,
    /// Base URL endpoint Google — dioverride ke wiremock di test integrasi.
    pub google_auth_base: String,
    pub google_token_base: String,
    /// URL penuh userinfo (di-mock di test).
    pub google_userinfo_url: String,
    // ===== upload & storage (fase 2) =====
    /// "s3" (S3/MinIO/R2) atau "local" (filesystem — dev tanpa MinIO).
    pub storage_driver: String,
    pub s3_endpoint: Option<String>,
    pub s3_bucket: Option<String>,
    pub s3_access_key: Option<String>,
    pub s3_secret_key: Option<String>,
    pub s3_region: Option<String>,
    /// Root penyimpanan untuk driver "local".
    pub storage_local_root: String,
    pub max_upload_bytes: usize,
    pub ffprobe_path: String,
    pub ffmpeg_path: String,
    // ===== worker & groq (fase 3) =====
    pub groq_max_retries: u32,
    pub groq_retry_base_ms: u64,
    pub groq_chunk_bytes: usize,
    pub groq_chunk_seconds: u64,
    pub worker_concurrency: usize,
    pub worker_poll_interval_ms: u64,
    pub audio_retention_days: i64,
}

impl Config {
    /// Membaca konfigurasi dari environment. Gagal (error jelas) bila nilai
    /// wajib kosong atau tidak valid — sesuai prinsip fail-fast.
    pub fn from_env() -> Result<Self> {
        let database_url = env_required("DATABASE_URL")?;
        let jwt_secret = env_required("JWT_SECRET")?;
        if jwt_secret.len() < 32 {
            bail!(
                "JWT_SECRET harus minimal 32 byte acak (ditemukan {} byte) — lihat docs/08-security.md",
                jwt_secret.len()
            );
        }

        // TODO(fase-3): GROQ_API_KEY menjadi wajib saat worker transkripsi aktif.
        let groq_api_key = env::var("GROQ_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let config = Self {
            port: env_parse("PORT", 8080)?,
            database_url,
            jwt_secret,
            groq_api_key,
            groq_base_url: env_string_or("GROQ_BASE_URL", "https://api.groq.com/openai/v1"),
            cors_allowed_origins: env_list_or(
                "CORS_ALLOWED_ORIGINS",
                vec!["http://localhost:5173".to_string()],
            ),
            log_format: match env::var("LOG_FORMAT").as_deref() {
                Ok("json") => LogFormat::Json,
                _ => LogFormat::Text,
            },
            access_token_ttl_secs: env_parse("ACCESS_TOKEN_TTL_SECS", 900)?,
            refresh_token_ttl_secs: env_parse("REFRESH_TOKEN_TTL_SECS", 2_592_000)?,
            cookie_secure: env_parse("COOKIE_SECURE", false)?,
            beta_invite_code: env_opt("BETA_INVITE_CODE").filter(|s| !s.is_empty()),
            google_client_id: env_opt("GOOGLE_CLIENT_ID").filter(|s| !s.is_empty()),
            google_client_secret: env_opt("GOOGLE_CLIENT_SECRET").filter(|s| !s.is_empty()),
            google_redirect_uri: env_string_or(
                "GOOGLE_REDIRECT_URI",
                "http://localhost:8080/api/v1/auth/google/callback",
            ),
            google_web_origin: env_string_or("GOOGLE_WEB_ORIGIN", "http://localhost:5173"),
            google_auth_base: env_string_or("GOOGLE_AUTH_BASE", "https://accounts.google.com"),
            google_token_base: env_string_or("GOOGLE_TOKEN_BASE", "https://oauth2.googleapis.com"),
            google_userinfo_url: env_string_or(
                "GOOGLE_USERINFO_URL",
                "https://openidconnect.googleapis.com/v1/userinfo",
            ),
            // ===== upload & storage =====
            storage_driver: resolve_storage_driver(),
            s3_endpoint: env_opt("S3_ENDPOINT"),
            s3_bucket: env_opt("S3_BUCKET"),
            s3_access_key: env_opt("S3_ACCESS_KEY"),
            s3_secret_key: env_opt("S3_SECRET_KEY"),
            s3_region: env_opt("S3_REGION"),
            storage_local_root: env_string_or("STORAGE_LOCAL_ROOT", "tmp/storage"),
            max_upload_bytes: env_parse("MAX_UPLOAD_BYTES", 209_715_200)?,
            ffprobe_path: env_string_or("FFPROBE_PATH", "ffprobe"),
            ffmpeg_path: env_string_or("FFMPEG_PATH", "ffmpeg"),
            groq_max_retries: env_parse("GROQ_MAX_RETRIES", 3)?,
            groq_retry_base_ms: env_parse("GROQ_RETRY_BASE_MS", 500)?,
            groq_chunk_bytes: env_parse("GROQ_CHUNK_BYTES", 26_214_400)?,
            groq_chunk_seconds: env_parse("GROQ_CHUNK_SECONDS", 600)?,
            worker_concurrency: env_parse("WORKER_CONCURRENCY", 4)?,
            worker_poll_interval_ms: env_parse("WORKER_POLL_INTERVAL_MS", 2_000)?,
            audio_retention_days: env_parse("AUDIO_RETENTION_DAYS", 30)?,
        };
        Ok(config)
    }

    /// Konfigurasi standar untuk unit test in-crate (tanpa I/O env).
    #[cfg(test)]
    pub fn default_for_test() -> Self {
        Self {
            port: 0,
            database_url: String::new(),
            jwt_secret: "test-secret-32-byte-integration-aaaa!".into(),
            groq_api_key: Some("test-key".into()),
            groq_base_url: "http://127.0.0.1:9".into(),
            cors_allowed_origins: vec![],
            log_format: LogFormat::Text,
            access_token_ttl_secs: 900,
            refresh_token_ttl_secs: 2_592_000,
            cookie_secure: false,
            beta_invite_code: None,
            google_client_id: None,
            google_client_secret: None,
            google_redirect_uri: "http://localhost:8080/api/v1/auth/google/callback".into(),
            google_web_origin: "http://localhost:5173".into(),
            google_auth_base: "https://accounts.google.com".into(),
            google_token_base: "https://oauth2.googleapis.com".into(),
            google_userinfo_url: "https://openidconnect.googleapis.com/v1/userinfo".into(),
            storage_driver: "local".into(),
            s3_endpoint: None,
            s3_bucket: None,
            s3_access_key: None,
            s3_secret_key: None,
            s3_region: None,
            storage_local_root: String::new(),
            max_upload_bytes: 1024 * 1024,
            ffprobe_path: "ffprobe".into(),
            ffmpeg_path: "ffmpeg".into(),
            groq_max_retries: 3,
            groq_retry_base_ms: 1,
            groq_chunk_bytes: 1024 * 1024,
            groq_chunk_seconds: 600,
            worker_concurrency: 1,
            worker_poll_interval_ms: 50,
            audio_retention_days: 30,
        }
    }
}

fn env_required(name: &str) -> Result<String> {
    let value = env::var(name)
        .with_context(|| format!("environment variable `{name}` wajib di-set"))?
        .trim()
        .to_string();
    if value.is_empty() {
        bail!("environment variable `{name}` tidak boleh kosong");
    }
    Ok(value)
}

fn env_string_or(name: &str, default: &str) -> String {
    env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn env_list_or(name: &str, default: Vec<String>) -> Vec<String> {
    let raw = env::var(name).unwrap_or_default();
    let items: Vec<String> = raw
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if items.is_empty() { default } else { items }
}

fn env_parse<T: std::str::FromStr>(name: &str, default: T) -> Result<T> {
    match env::var(name) {
        Ok(s) if !s.trim().is_empty() => s
            .trim()
            .parse()
            .map_err(|_| anyhow::anyhow!("environment variable `{name}` tidak valid")),
        _ => Ok(default),
    }
}

fn env_opt(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Default: "s3" bila kredensial S3 tersedia; selain itu "local" (dev tanpa MinIO).
fn resolve_storage_driver() -> String {
    let explicit = env_opt("STORAGE_DRIVER").map(|s| s.to_lowercase());
    match explicit.as_deref() {
        Some("s3") => "s3".to_string(),
        Some("local") => "local".to_string(),
        Some(other) => panic!("STORAGE_DRIVER tidak valid: {other} (pilihan: s3 | local)"),
        None => {
            if env_opt("S3_ENDPOINT").is_some() && env_opt("S3_BUCKET").is_some() {
                "s3".to_string()
            } else {
                "local".to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Catatan: mutasi env harus serial — kumpulkan assertion dalam satu test.
    // Edition 2024: set_var unsafe.
    #[test]
    fn config_validasi_wajib() {
        unsafe {
            env::set_var(
                "DATABASE_URL",
                "postgres://app:dev@localhost:5432/transcribe",
            );
            env::set_var("JWT_SECRET", "pendek");
        }
        let err = Config::from_env().unwrap_err();
        assert!(err.to_string().contains("JWT_SECRET"));

        unsafe {
            env::set_var("JWT_SECRET", "0123456789abcdef0123456789abcdef");
            env::set_var("PORT", "8090");
        }
        let cfg = Config::from_env().unwrap();
        assert_eq!(cfg.port, 8090);
        assert_eq!(cfg.cors_allowed_origins, vec!["http://localhost:5173"]);

        unsafe {
            env::set_var("PORT", "bukan-angka");
        }
        assert!(Config::from_env().is_err());
    }
}

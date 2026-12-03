//! Integration test SSO Google — token & userinfo di-mock wiremock.
//! Butuh: Postgres lokal (DATABASE_URL).

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use transcribe_api::{
    app,
    config::{Config, LogFormat},
    state::AppState,
};

fn test_config(google: GoogleMock) -> Config {
    let _ = tracing_subscriber::fmt()
        .with_test_writer()
        .with_env_filter("transcribe_api=warn,sqlx=warn")
        .try_init();
    Config {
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
        google_client_id: Some("google-client-id".into()),
        google_client_secret: Some("google-secret".into()),
        google_redirect_uri: "http://localhost:8080/api/v1/auth/google/callback".into(),
        google_web_origin: "http://localhost:5173".into(),
        google_auth_base: google.auth_base,
        google_token_base: google.token_base,
        google_userinfo_url: google.userinfo_url,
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

struct GoogleMock {
    auth_base: String,
    token_base: String,
    userinfo_url: String,
}

/// Pasang mock token+userinfo di server; sub/email/verified configurable.
async fn mount_google(server: &MockServer, sub: &str, email: &str, verified: bool) {
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "mock-access-token",
            "token_type": "Bearer",
        })))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/userinfo"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "sub": sub,
            "email": email,
            "email_verified": verified,
            "name": "Budi Santoso",
            "picture": "https://lh3.googleusercontent.com/x",
        })))
        .mount(server)
        .await;
}

fn ip() -> String {
    format!("10.{}.{}.{}", rnd(), rnd(), rnd() + 1)
}

fn rnd() -> u32 {
    (uuid::Uuid::now_v7().to_u128_le() % 250) as u32
}

async fn oneshot(router: &axum::Router, req: Request<Body>) -> axum::http::Response<Body> {
    router.clone().oneshot(req).await.unwrap()
}

/// Ambil state JWT dari respons /auth/google/url (`extra` — query tambahan, mis. kode undangan).
async fn get_state(router: &axum::Router, extra: &str) -> String {
    let res = oneshot(
        router,
        Request::builder()
            .uri(format!("/api/v1/auth/google/url?next=/dashboard{extra}"))
            .header("x-forwarded-for", ip())
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    let url = v["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth"));
    assert!(url.contains("client_id=google-client-id"));
    url.split("state=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_string()
}

#[sqlx::test(migrations = "./migrations")]
async fn google_flow_lengkap(pool: PgPool) {
    let server = MockServer::start().await;
    mount_google(&server, "google-sub-123", "budi@example.com", true).await;

    let cfg = test_config(GoogleMock {
        auth_base: "https://accounts.google.com".into(),
        token_base: server.uri(),
        userinfo_url: format!("{}/v1/userinfo", server.uri()),
    });
    let state = AppState::for_test(pool.clone(), cfg.clone());
    let router = app(state);

    // 1) URL authorize dengan state valid.
    let state_jwt = get_state(&router, "").await;

    // 2) Callback → user baru dibuat + redirect + cookie refresh.
    let res = oneshot(
        &router,
        Request::builder()
            .uri(format!(
                "/api/v1/auth/google/callback?code=abc123&state={}",
                urlencode(&state_jwt)
            ))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FOUND);
    let location = res.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(
        location, "http://localhost:5173/dashboard?sso=ok",
        "redirect ke web"
    );
    let cookies: Vec<String> = res
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().to_string())
        .collect();
    assert!(!cookies.is_empty(), "cookie refresh ter-set");

    // User tersimpan dengan google_sub, tanpa password.
    let user: (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT google_sub, password_hash FROM users WHERE email = 'budi@example.com'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(user.0.as_deref(), Some("google-sub-123"));
    assert_eq!(user.1, None, "akun SSO-only tanpa password");

    // 3) Cookie refresh benar-benar memulihkan sesi (alur web setelah redirect).
    let cookie = cookies
        .iter()
        .find(|c| c.starts_with("rt="))
        .expect("cookie rt ada");
    let token = cookie.split(';').next().unwrap().to_string();
    let res = oneshot(
        &router,
        Request::builder()
            .method("POST")
            .uri("/api/v1/auth/refresh")
            .header(header::COOKIE, &token)
            .header("x-forwarded-for", ip())
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK, "refresh dari cookie Google");

    // 4) Login ulang dengan sub yang sama → user sama (bukan duplikat).
    let state_jwt2 = get_state(&router, "").await;
    let res = oneshot(
        &router,
        Request::builder()
            .uri(format!(
                "/api/v1/auth/google/callback?code=def456&state={}",
                urlencode(&state_jwt2)
            ))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FOUND);
    let jumlah: (i64,) =
        sqlx::query_as("SELECT count(*) FROM users WHERE email = 'budi@example.com'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(jumlah.0, 1, "tidak ada duplikasi akun");
}

#[sqlx::test(migrations = "./migrations")]
async fn google_link_akun_password_yang_ada(pool: PgPool) {
    let state = AppState::for_test(
        pool.clone(),
        test_config(GoogleMock {
            auth_base: "https://accounts.google.com".into(),
            token_base: "http://127.0.0.1:9".into(),
            userinfo_url: "http://127.0.0.1:9/v1/userinfo".into(),
        }),
    );
    let router = app(state);

    // Buat akun email+password biasa.
    let reg =
        json!({ "email": "lama@example.com", "password": "rahasia-aman-2026", "name": "Lama" });
    let res = oneshot(
        &router,
        Request::builder()
            .method("POST")
            .uri("/api/v1/auth/register")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", ip())
            .body(Body::from(reg.to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);

    // Login Google dengan email sama → akun ter-link (password tetap ada).
    let server = MockServer::start().await;
    mount_google(&server, "sub-lama", "lama@example.com", true).await;
    let state2 = AppState::for_test(
        pool.clone(),
        test_config(GoogleMock {
            auth_base: "https://accounts.google.com".into(),
            token_base: server.uri(),
            userinfo_url: format!("{}/v1/userinfo", server.uri()),
        }),
    );
    let router2 = app(state2);
    let state_jwt = get_state(&router2, "").await;
    let res = oneshot(
        &router2,
        Request::builder()
            .uri(format!(
                "/api/v1/auth/google/callback?code=abc&state={}",
                urlencode(&state_jwt)
            ))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FOUND);

    let row: (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT google_sub, password_hash FROM users WHERE email = 'lama@example.com'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.0.as_deref(), Some("sub-lama"));
    assert!(row.1.is_some(), "password tetap tersimpan");

    // Login password masih jalan (akun ter-link, bukan diubah).
    let login = json!({ "email": "lama@example.com", "password": "rahasia-aman-2026" });
    let res = oneshot(
        &router,
        Request::builder()
            .method("POST")
            .uri("/api/v1/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", ip())
            .body(Body::from(login.to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn google_email_belum_verifikasi_ditolak(pool: PgPool) {
    let server = MockServer::start().await;
    mount_google(&server, "sub-x", "belum@example.com", false).await;
    let state = AppState::for_test(
        pool.clone(),
        test_config(GoogleMock {
            auth_base: "https://accounts.google.com".into(),
            token_base: server.uri(),
            userinfo_url: format!("{}/v1/userinfo", server.uri()),
        }),
    );
    let router = app(state);

    let state_jwt = get_state(&router, "").await;
    let res = oneshot(
        &router,
        Request::builder()
            .uri(format!(
                "/api/v1/auth/google/callback?code=abc&state={}",
                urlencode(&state_jwt)
            ))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FOUND);
    let location = res.headers()[header::LOCATION].to_str().unwrap();
    assert!(
        location.contains("sso=gagal"),
        "ditolak dengan pesan: {location}"
    );

    let jumlah: (i64,) =
        sqlx::query_as("SELECT count(*) FROM users WHERE email = 'belum@example.com'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(jumlah.0, 0, "user tidak dibuat");
}

#[sqlx::test(migrations = "./migrations")]
async fn google_state_tidak_valid(pool: PgPool) {
    let state = AppState::for_test(
        pool.clone(),
        test_config(GoogleMock {
            auth_base: "https://accounts.google.com".into(),
            token_base: "http://127.0.0.1:9".into(),
            userinfo_url: "http://127.0.0.1:9/v1/userinfo".into(),
        }),
    );
    let router = app(state);

    let res = oneshot(
        &router,
        Request::builder()
            .uri("/api/v1/auth/google/callback?code=abc&state=sampah")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FOUND);
    assert!(
        res.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .contains("sso=gagal")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn google_batal_dan_nonaktif(pool: PgPool) {
    let state = AppState::for_test(
        pool.clone(),
        test_config(GoogleMock {
            auth_base: "https://accounts.google.com".into(),
            token_base: "http://127.0.0.1:9".into(),
            userinfo_url: "http://127.0.0.1:9/v1/userinfo".into(),
        }),
    );
    let router = app(state);

    // User membatalkan consent (Google kirim error) → redirect gagal.
    let res = oneshot(
        &router,
        Request::builder()
            .uri("/api/v1/auth/google/callback?error=access_denied")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FOUND);
    assert!(
        res.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .contains("sso=gagal")
    );

    // SSO dimatikan → /auth/google/url 409.
    let mut cfg = test_config(GoogleMock {
        auth_base: "https://accounts.google.com".into(),
        token_base: "http://127.0.0.1:9".into(),
        userinfo_url: "http://127.0.0.1:9/v1/userinfo".into(),
    });
    cfg.google_client_id = None;
    let router_off = app(AppState::for_test(pool.clone(), cfg));
    let res = oneshot(
        &router_off,
        Request::builder()
            .uri("/api/v1/auth/google/url")
            .header("x-forwarded-for", ip())
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CONFLICT);
}

#[sqlx::test(migrations = "./migrations")]
async fn google_beta_tertutup_butuh_kode_undangan(pool: PgPool) {
    let server = MockServer::start().await;
    mount_google(&server, "sub-beta", "beta@example.com", true).await;

    let mut cfg = test_config(GoogleMock {
        auth_base: "https://accounts.google.com".into(),
        token_base: server.uri(),
        userinfo_url: format!("{}/v1/userinfo", server.uri()),
    });
    cfg.beta_invite_code = Some("kode-beta-2026".into());
    let router = app(AppState::for_test(pool.clone(), cfg));

    // Tanpa kode → akun baru ditolak (login akun lama tetap boleh).
    let state_jwt = get_state(&router, "").await;
    let res = oneshot(
        &router,
        Request::builder()
            .uri(format!(
                "/api/v1/auth/google/callback?code=abc&state={}",
                urlencode(&state_jwt)
            ))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FOUND);
    assert!(
        res.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .contains("sso=gagal")
    );
    let n: (i64,) = sqlx::query_as("SELECT count(*) FROM users WHERE email = 'beta@example.com'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n.0, 0, "tanpa kode undangan, akun tidak dibuat");

    // Dengan kode valid → akun dibuat.
    let state_jwt = get_state(&router, "&invite=kode-beta-2026").await;
    let res = oneshot(
        &router,
        Request::builder()
            .uri(format!(
                "/api/v1/auth/google/callback?code=abc&state={}",
                urlencode(&state_jwt)
            ))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FOUND);
    assert!(
        res.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .contains("sso=ok")
    );
    let n: (i64,) = sqlx::query_as("SELECT count(*) FROM users WHERE email = 'beta@example.com'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n.0, 1, "dengan kode valid, akun dibuat");

    // Login ulang (akun sudah ada) TIDAK butuh kode lagi.
    let state_jwt = get_state(&router, "").await;
    let res = oneshot(
        &router,
        Request::builder()
            .uri(format!(
                "/api/v1/auth/google/callback?code=abc&state={}",
                urlencode(&state_jwt)
            ))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::FOUND);
    assert!(
        res.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .contains("sso=ok")
    );
}

fn urlencode(s: &str) -> String {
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
